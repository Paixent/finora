//! Was Plugins von Finora abfragen können. Jede Methode gehört zu einem Recht;
//! ohne Freigabe antwortet Finora mit einem Fehler. Plugins sehen nie IBANs,
//! Mandats- oder Gläubiger-IDs und nie die Daten anderer Plugins.

use std::collections::HashMap;

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};

use super::runtime::HostError;
use crate::ledger::reports::{self, PeriodKind};
use crate::ledger::transactions::{self, Transaction, TxFilter};
use crate::ledger::{accounts, budgets, categories};

/// Größter Wert unter einem Schlüssel.
pub const MAX_VALUE: usize = 1024 * 1024;
/// Alle Daten eines Plugins zusammen.
pub const MAX_TOTAL: i64 = 16 * 1024 * 1024;
pub const MAX_KEYS: i64 = 10_000;

/// Was ein Aufruf über seine Umgebung weiß.
#[derive(Debug, Clone)]
pub struct Context {
    pub plugin_id: String,
    pub permissions: Vec<String>,
    pub today: NaiveDate,
    /// Kategorienamen in der Sprache der Oberfläche (ID → Name)
    pub category_names: HashMap<String, String>,
}

fn err(code: &'static str, msg: impl Into<String>) -> HostError {
    HostError::new(code, msg)
}

fn db(e: impl std::fmt::Display) -> HostError {
    err("internal", e.to_string())
}

fn str_param<'a>(params: &'a Value, name: &str) -> Option<&'a str> {
    params.get(name).and_then(Value::as_str)
}

/// Recht, das eine Methode braucht.
fn permission(method: &str) -> Option<&'static str> {
    let area = method.split('.').next().unwrap_or("");
    super::manifest::PERMISSIONS
        .iter()
        .find(|p| **p == area)
        .copied()
}

/// Führt eine Methode aus (ohne `log`, das schreibt der Aufrufer selbst).
pub fn dispatch(
    conn: &Connection,
    ctx: &Context,
    method: &str,
    params: &Value,
) -> Result<Value, HostError> {
    let Some(perm) = permission(method) else {
        return Err(err("unknown", format!("unbekannte Methode {method}")));
    };
    if !ctx.permissions.iter().any(|p| p == perm) {
        return Err(err(
            "permission",
            format!("das Recht {perm:?} ist nicht freigegeben"),
        ));
    }
    match method {
        "storage.get" => storage_get(conn, ctx, params),
        "storage.set" => storage_set(conn, ctx, params),
        "storage.delete" => storage_delete(conn, ctx, params),
        "storage.list" => storage_list(conn, ctx, params, false),
        "storage.entries" => storage_list(conn, ctx, params, true),
        "accounts.list" => accounts_list(conn),
        "categories.list" => categories_list(conn, ctx),
        "transactions.query" => transactions_query(conn, params),
        "reports.get" => report(conn, ctx, params),
        "budgets.list" => budgets_list(conn, ctx, params),
        _ => Err(err("unknown", format!("unbekannte Methode {method}"))),
    }
}

// ---------- Eigene Daten ----------

fn key(params: &Value) -> Result<&str, HostError> {
    let k = str_param(params, "key").unwrap_or("");
    if k.is_empty() || k.chars().count() > 200 {
        return Err(err("invalid", "key muss 1 bis 200 Zeichen lang sein"));
    }
    Ok(k)
}

fn storage_get(conn: &Connection, ctx: &Context, params: &Value) -> Result<Value, HostError> {
    let key = key(params)?;
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM plugin_data WHERE plugin_id = ?1 AND key = ?2",
            params![ctx.plugin_id, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    Ok(raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

/// Belegter Platz eines Plugins in Bytes und Anzahl der Schlüssel.
pub fn usage(conn: &Connection, plugin_id: &str) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        "SELECT COALESCE(SUM(LENGTH(key) + LENGTH(value)), 0), COUNT(*)
         FROM plugin_data WHERE plugin_id = ?1",
        [plugin_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

fn storage_set(conn: &Connection, ctx: &Context, params: &Value) -> Result<Value, HostError> {
    let key = key(params)?;
    let value = params.get("value").cloned().unwrap_or(Value::Null);
    if value.is_null() {
        return storage_delete(conn, ctx, params).map(|_| Value::Null);
    }
    let text = serde_json::to_string(&value).map_err(db)?;
    if text.len() > MAX_VALUE {
        return Err(err("limit", "Wert größer als 1 MB"));
    }
    let (used, keys) = usage(conn, &ctx.plugin_id).map_err(db)?;
    let old: i64 = conn
        .query_row(
            "SELECT LENGTH(key) + LENGTH(value) FROM plugin_data WHERE plugin_id = ?1 AND key = ?2",
            params![ctx.plugin_id, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?
        .unwrap_or(-1);
    if old < 0 && keys >= MAX_KEYS {
        return Err(err("limit", "zu viele Einträge"));
    }
    if used - old.max(0) + (key.len() + text.len()) as i64 > MAX_TOTAL {
        return Err(err("limit", "Speicher des Plugins ist voll (16 MB)"));
    }
    conn.execute(
        "INSERT INTO plugin_data (plugin_id, key, value, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (plugin_id, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![ctx.plugin_id, key, text, crate::ledger::now()],
    )
    .map_err(db)?;
    Ok(Value::Null)
}

fn storage_delete(conn: &Connection, ctx: &Context, params: &Value) -> Result<Value, HostError> {
    let key = key(params)?;
    let n = conn
        .execute(
            "DELETE FROM plugin_data WHERE plugin_id = ?1 AND key = ?2",
            params![ctx.plugin_id, key],
        )
        .map_err(db)?;
    Ok(Value::Bool(n > 0))
}

fn storage_list(
    conn: &Connection,
    ctx: &Context,
    params: &Value,
    with_values: bool,
) -> Result<Value, HostError> {
    let prefix = str_param(params, "prefix").unwrap_or("");
    // Präfix-Suche ohne LIKE, damit % und _ im Schlüssel nichts bedeuten.
    let mut stmt = conn
        .prepare(
            "SELECT key, value FROM plugin_data
             WHERE plugin_id = ?1 AND substr(key, 1, length(?2)) = ?2 ORDER BY key",
        )
        .map_err(db)?;
    let rows = stmt
        .query_map(params![ctx.plugin_id, prefix], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(db)?;
    let mut out = Vec::new();
    for row in rows {
        let (k, v) = row.map_err(db)?;
        if with_values {
            let value: Value = serde_json::from_str(&v).unwrap_or(Value::Null);
            out.push(json!({ "key": k, "value": value }));
        } else {
            out.push(Value::String(k));
        }
    }
    Ok(Value::Array(out))
}

// ---------- Daten aus Finora (nur mit Freigabe) ----------

fn accounts_list(conn: &Connection) -> Result<Value, HostError> {
    let list = accounts::list(conn).map_err(db)?;
    Ok(Value::Array(
        list.into_iter()
            .map(|a| {
                json!({
                    "id": a.id,
                    "name": a.name,
                    "kind": a.kind,
                    "currency": a.currency,
                    "balance": a.balance,
                    "archived": a.archived,
                    "overdraftLimit": a.overdraft_limit,
                })
            })
            .collect(),
    ))
}

fn category_name(ctx: &Context, c: &categories::Category) -> String {
    ctx.category_names
        .get(&c.id)
        .cloned()
        .or_else(|| c.name.clone())
        .or_else(|| c.builtin_key.clone())
        .unwrap_or_else(|| c.id.clone())
}

fn categories_list(conn: &Connection, ctx: &Context) -> Result<Value, HostError> {
    let list = categories::list(conn).map_err(db)?;
    Ok(Value::Array(
        list.iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "parentId": c.parent_id,
                    "name": category_name(ctx, c),
                    "kind": c.kind,
                    "color": c.color,
                })
            })
            .collect(),
    ))
}

/// Buchung ohne Bankdetails (keine IBAN, BIC, Mandat, Gläubiger-ID).
fn slim(t: &Transaction) -> Value {
    json!({
        "id": t.id,
        "accountId": t.account_id,
        "date": t.booking_date,
        "amount": t.amount,
        "currency": t.currency,
        "counterparty": t.counterparty,
        "purpose": t.purpose,
        "categoryId": t.category_id,
        "note": t.note,
    })
}

fn transactions_query(conn: &Connection, params: &Value) -> Result<Value, HostError> {
    let date = |name: &str| -> Result<Option<String>, HostError> {
        match str_param(params, name) {
            None => Ok(None),
            Some(d) if crate::ledger::valid_date(d) => Ok(Some(d.to_string())),
            Some(_) => Err(err("invalid", format!("{name} muss YYYY-MM-DD sein"))),
        }
    };
    let filter = TxFilter {
        account_id: str_param(params, "accountId").map(str::to_string),
        category_id: str_param(params, "categoryId").map(str::to_string),
        search: str_param(params, "search").map(str::to_string),
        from: date("from")?,
        to: date("to")?,
        limit: Some(params["limit"].as_u64().unwrap_or(200).clamp(1, 500) as u32),
        offset: params["offset"]
            .as_u64()
            .map(|o| o.min(u32::MAX as u64) as u32),
        ..TxFilter::default()
    };
    let page = transactions::query(conn, &filter).map_err(db)?;
    Ok(json!({
        "items": page.items.iter().map(slim).collect::<Vec<_>>(),
        "total": page.total,
        "income": page.income,
        "expense": page.expense,
    }))
}

/// Ergänzt `name` bei Zeilen mit `categoryId`.
fn name_lines(
    lines: &mut Value,
    names: &HashMap<String, String>,
    all: &[categories::Category],
    ctx: &Context,
) {
    for line in lines.as_array_mut().into_iter().flatten() {
        let id = line["categoryId"].as_str().map(str::to_string);
        let name = match id {
            Some(id) => names.get(&id).cloned().or_else(|| {
                all.iter()
                    .find(|c| c.id == id)
                    .map(|c| category_name(ctx, c))
            }),
            None => None,
        };
        if let Some(obj) = line.as_object_mut() {
            obj.insert(
                "name".into(),
                name.map(Value::String).unwrap_or(Value::Null),
            );
        }
    }
}

fn report(conn: &Connection, ctx: &Context, params: &Value) -> Result<Value, HostError> {
    let kind = match str_param(params, "kind").unwrap_or("month") {
        "month" => PeriodKind::Month,
        "year" => PeriodKind::Year,
        _ => return Err(err("invalid", "kind muss month oder year sein")),
    };
    let key = str_param(params, "key").unwrap_or("");
    let r = reports::report(conn, kind, key, ctx.today).map_err(|e| match e {
        crate::error::FinoraError::Invalid(_) => err("invalid", "ungültiger Zeitraum"),
        other => db(other),
    })?;
    let largest: Vec<Value> = r.largest.iter().map(slim).collect();
    let mut v = serde_json::to_value(&r).map_err(db)?;
    let all = categories::list(conn).map_err(db)?;
    if let Some(obj) = v.as_object_mut() {
        obj.insert("largest".into(), Value::Array(largest));
        for field in ["expenses", "income"] {
            if let Some(lines) = obj.get_mut(field) {
                name_lines(lines, &ctx.category_names, &all, ctx);
            }
        }
    }
    Ok(v)
}

fn budgets_list(conn: &Connection, ctx: &Context, params: &Value) -> Result<Value, HostError> {
    let month = str_param(params, "month")
        .map(str::to_string)
        .unwrap_or_else(|| ctx.today.format("%Y-%m").to_string());
    let list = budgets::list(conn, &month, ctx.today).map_err(|e| match e {
        crate::error::FinoraError::Invalid(_) => err("invalid", "month muss YYYY-MM sein"),
        other => db(other),
    })?;
    let mut v = serde_json::to_value(&list).map_err(db)?;
    let all = categories::list(conn).map_err(db)?;
    name_lines(&mut v, &ctx.category_names, &all, ctx);
    Ok(v)
}

/// Löscht alle Daten eines Plugins.
pub fn clear(conn: &Connection, plugin_id: &str) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM plugin_data WHERE plugin_id = ?1", [plugin_id])
}

/// Alle Daten eines Plugins als JSON-Objekt (für die Sicherung durch den Nutzer).
pub fn export(conn: &Connection, plugin_id: &str) -> rusqlite::Result<Map<String, Value>> {
    let mut stmt =
        conn.prepare("SELECT key, value FROM plugin_data WHERE plugin_id = ?1 ORDER BY key")?;
    let rows = stmt.query_map([plugin_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Map::new();
    for row in rows {
        let (k, v) = row?;
        out.insert(k, serde_json::from_str(&v).unwrap_or(Value::Null));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_conn;

    fn ctx(perms: &[&str]) -> Context {
        Context {
            plugin_id: "test".into(),
            permissions: perms.iter().map(|s| s.to_string()).collect(),
            today: NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            category_names: HashMap::from([("b-food".to_string(), "Essen".to_string())]),
        }
    }

    #[test]
    fn storage_is_private_per_plugin() {
        let (_dir, conn) = test_conn();
        let a = ctx(&["storage"]);
        let mut b = ctx(&["storage"]);
        b.plugin_id = "other".into();
        dispatch(
            &conn,
            &a,
            "storage.set",
            &json!({"key": "x", "value": {"n": 1}}),
        )
        .unwrap();
        dispatch(&conn, &a, "storage.set", &json!({"key": "y_1", "value": 2})).unwrap();
        dispatch(&conn, &a, "storage.set", &json!({"key": "y%", "value": 3})).unwrap();
        assert_eq!(
            dispatch(&conn, &a, "storage.get", &json!({"key": "x"})).unwrap(),
            json!({"n": 1})
        );
        assert_eq!(
            dispatch(&conn, &b, "storage.get", &json!({"key": "x"})).unwrap(),
            Value::Null
        );
        assert_eq!(
            dispatch(&conn, &a, "storage.list", &json!({"prefix": "y_"})).unwrap(),
            json!(["y_1"])
        );
        assert_eq!(
            dispatch(&conn, &a, "storage.entries", &json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            dispatch(&conn, &a, "storage.delete", &json!({"key": "x"})).unwrap(),
            json!(true)
        );
        assert_eq!(export(&conn, "test").unwrap().len(), 2);
        assert_eq!(clear(&conn, "test").unwrap(), 2);
        assert!(dispatch(&conn, &a, "storage.get", &json!({"key": ""})).is_err());
    }

    #[test]
    fn storage_limits() {
        let (_dir, conn) = test_conn();
        let a = ctx(&["storage"]);
        let big = "x".repeat(MAX_VALUE + 1);
        let e = dispatch(
            &conn,
            &a,
            "storage.set",
            &json!({"key": "big", "value": big}),
        )
        .unwrap_err();
        assert_eq!(e.code, "limit");
    }

    #[test]
    fn permissions_are_enforced() {
        let (_dir, conn) = test_conn();
        crate::ledger::categories::seed_defaults(&conn).unwrap();
        let none = ctx(&["storage"]);
        for method in [
            "accounts.list",
            "categories.list",
            "transactions.query",
            "reports.get",
            "budgets.list",
        ] {
            let e = dispatch(&conn, &none, method, &json!({})).unwrap_err();
            assert_eq!(e.code, "permission", "{method}");
        }
        assert_eq!(
            dispatch(&conn, &none, "files.read", &json!({}))
                .unwrap_err()
                .code,
            "unknown"
        );
        let all = ctx(&[
            "storage",
            "accounts",
            "categories",
            "transactions",
            "reports",
            "budgets",
        ]);
        let cats = dispatch(&conn, &all, "categories.list", &json!({})).unwrap();
        let food = cats
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "b-food")
            .unwrap();
        assert_eq!(food["name"], "Essen");
        assert!(
            dispatch(&conn, &all, "accounts.list", &json!({}))
                .unwrap()
                .is_array()
        );
        let report = dispatch(
            &conn,
            &all,
            "reports.get",
            &json!({"kind": "month", "key": "2026-11"}),
        )
        .unwrap();
        assert_eq!(report["period"]["key"], "2026-11");
        assert!(
            dispatch(
                &conn,
                &all,
                "reports.get",
                &json!({"kind": "month", "key": "11/2026"})
            )
            .is_err()
        );
        assert!(
            dispatch(&conn, &all, "budgets.list", &json!({"month": "2026-12"}))
                .unwrap()
                .is_array()
        );
        let txs = dispatch(
            &conn,
            &all,
            "transactions.query",
            &json!({"from": "2026-01-01"}),
        )
        .unwrap();
        assert_eq!(txs["total"], 0);
        assert!(
            dispatch(
                &conn,
                &all,
                "transactions.query",
                &json!({"from": "gestern"})
            )
            .is_err()
        );
    }
}
