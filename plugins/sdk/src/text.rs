//! Texte in mehreren Sprachen. Ein Plugin bringt seine Texte als JSON mit:
//! `{"de": {"title": "Hallo {name}"}, "en": {"title": "Hello {name}"}}`.

use serde_json::Value;

pub struct Texts {
    table: Value,
    locale: String,
}

impl Texts {
    /// `json`: die Texte des Plugins, `locale`: Sprache aus dem [`crate::Context`].
    pub fn new(json: &str, locale: &str) -> Self {
        Self {
            table: serde_json::from_str(json).unwrap_or(Value::Null),
            locale: locale.split('-').next().unwrap_or("en").to_string(),
        }
    }

    /// Text zum Schlüssel; fehlt er in der Sprache, gilt Englisch, dann Deutsch.
    pub fn t(&self, key: &str) -> String {
        [self.locale.as_str(), "en", "de"]
            .iter()
            .find_map(|l| self.table[*l][key].as_str())
            .unwrap_or(key)
            .to_string()
    }

    /// Text mit Platzhaltern, z. B. `f("title", &[("name", "Anna")])`.
    pub fn f(&self, key: &str, params: &[(&str, &str)]) -> String {
        let mut s = self.t(key);
        for (name, value) in params {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }

    /// Text mit Platzhaltern, die Finora formatiert (Beträge, Daten …): ergibt
    /// Inline-Teile, z. B. `parts("overdue", &[("date", ui::date("2026-12-01"))])`.
    pub fn parts(&self, key: &str, params: &[(&str, Value)]) -> Value {
        let mut out: Vec<Value> = Vec::new();
        let mut rest = self.t(key);
        loop {
            let next = params
                .iter()
                .filter_map(|(name, v)| rest.find(&format!("{{{name}}}")).map(|i| (i, *name, v)))
                .min_by_key(|(i, _, _)| *i);
            let Some((i, name, value)) = next else { break };
            if i > 0 {
                out.push(Value::String(rest[..i].to_string()));
            }
            out.push(value.clone());
            rest = rest[i + name.len() + 2..].to_string();
        }
        if !rest.is_empty() {
            out.push(Value::String(rest));
        }
        Value::Array(out)
    }

    /// Einzahl (`<key>.one`) bei `n == 1`, sonst Mehrzahl mit `{n}`.
    pub fn count(&self, key: &str, n: i64) -> String {
        let one = format!("{key}.one");
        if n == 1 && self.t(&one) != one {
            return self.t(&one);
        }
        self.f(key, &[("n", &n.to_string())])
    }

    /// Sprachcode, z. B. `de`.
    pub fn locale(&self) -> &str {
        &self.locale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_english() {
        let t = Texts::new(
            r#"{"de":{"a":"Hallo {n}"},"en":{"a":"Hi {n}","b":"Bye"}}"#,
            "de-AT",
        );
        assert_eq!(t.f("a", &[("n", "Anna")]), "Hallo Anna");
        assert_eq!(t.t("b"), "Bye");
        assert_eq!(t.t("c"), "c");
    }

    #[test]
    fn parts_and_counts() {
        let t = Texts::new(
            r#"{"en":{"a":"due {date}!","n.one":"1 item","n":"{n} items"}}"#,
            "en",
        );
        let p = t.parts("a", &[("date", serde_json::json!({"date": "2026-01-01"}))]);
        assert_eq!(p, serde_json::json!(["due ", {"date": "2026-01-01"}, "!"]));
        assert_eq!(t.count("n", 1), "1 item");
        assert_eq!(t.count("n", 3), "3 items");
    }
}
