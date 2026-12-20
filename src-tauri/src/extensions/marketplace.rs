//! Marketplace: Listen von Themes, Sprachen und Plugins aus GitHub-Repositories.
//!
//! Die offizielle Liste liegt im Finora-Repository (`marketplace/index.json`).
//! Weitere Quellen sind GitHub-Repositories mit einer Datei
//! `finora-marketplace.json` im Hauptzweig. Heruntergeladen wird nur von GitHub,
//! jede Datei wird mit ihrer SHA-256-Prüfsumme aus der Liste verglichen und danach
//! wie jede andere Erweiterung geprüft.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{
    Text, compare_versions, ext, read_line, read_text, valid_id, valid_lang, valid_version,
};
use crate::error::Result;

/// Repository der offiziellen Liste.
pub const OFFICIAL: &str = "Paixent/finora";
const OFFICIAL_URL: &str =
    "https://raw.githubusercontent.com/Paixent/finora/main/marketplace/index.json";
const USER_AGENT: &str = concat!("Finora/", env!("CARGO_PKG_VERSION"));
const MAX_INDEX: usize = 2 * 1024 * 1024;
const MAX_ITEMS: usize = 500;
/// Höchstens so viele eigene Quellen.
pub const MAX_SOURCES: usize = 20;

/// Hosts, von denen Finora Erweiterungen lädt (GitHub-Dateien und Release-Downloads).
const HOSTS: [&str; 4] = [
    "raw.githubusercontent.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Theme,
    Language,
    Plugin,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Theme => "theme",
            Kind::Language => "language",
            Kind::Plugin => "plugin",
        }
    }

    pub fn max_size(self) -> usize {
        match self {
            Kind::Theme => super::themes::MAX_SIZE,
            Kind::Language => super::locales::MAX_SIZE,
            Kind::Plugin => crate::plugins::MAX_SIZE,
        }
    }
}

/// Ein Eintrag der Liste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: Kind,
    /// Kennung des Themes/Plugins bzw. Sprachcode
    pub id: String,
    pub version: String,
    pub name: Text,
    pub description: Option<Text>,
    pub author: Option<String>,
    /// Repository der Erweiterung (`owner/name`), wird als Link gezeigt
    pub repo: Option<String>,
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
    pub min_app_version: Option<String>,
    /// Vorschaufarben eines Themes (`#rrggbb`)
    pub colors: Vec<String>,
    /// Rechte eines Plugins
    pub permissions: Vec<String>,
    /// Quelle (`owner/name`), aus der der Eintrag stammt
    pub source: String,
    /// Passt zur installierten Version von Finora
    pub compatible: bool,
}

/// Ergebnis für eine Quelle.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub repo: String,
    pub name: Option<String>,
    pub items: Vec<Item>,
    /// Fehlergrund, falls die Liste nicht geladen werden konnte
    pub error: Option<String>,
}

/// `owner/name` wie bei GitHub.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let owner_ok = (1..=39).contains(&owner.len())
        && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let name_ok = (1..=100).contains(&name.len())
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    owner_ok && name_ok
}

/// Macht aus Eingaben wie `https://github.com/owner/name` oder `owner/name.git` → `owner/name`.
pub fn normalize_repo(input: &str) -> Option<String> {
    let s = input.trim().trim_end_matches('/');
    let s = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .unwrap_or(s);
    let s = s.strip_suffix(".git").unwrap_or(s);
    let parts: Vec<&str> = s.split('/').collect();
    let repo = parts.get(..2)?.join("/");
    valid_repo(&repo).then_some(repo)
}

fn index_url(repo: &str) -> String {
    if repo.eq_ignore_ascii_case(OFFICIAL) {
        OFFICIAL_URL.to_string()
    } else {
        format!("https://raw.githubusercontent.com/{repo}/HEAD/finora-marketplace.json")
    }
}

/// Nur https und nur GitHub.
pub fn allowed_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    HOSTS.contains(&host) && !rest.contains("..") && !url.contains(char::is_whitespace)
}

fn valid_sha(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Liest einen Eintrag; ungültige Einträge werden übersprungen.
fn parse_item(v: &Value, source: &str) -> Option<Item> {
    let kind: Kind = serde_json::from_value(v.get("kind")?.clone()).ok()?;
    let id = v["id"].as_str()?.to_string();
    let id_ok = match kind {
        Kind::Language => valid_lang(&id),
        _ => valid_id(&id),
    };
    let url = v["url"].as_str()?.to_string();
    let sha256 = v["sha256"].as_str()?.to_lowercase();
    let version = v["version"]
        .as_str()
        .filter(|s| valid_version(s))?
        .to_string();
    if !id_ok || !allowed_url(&url) || !valid_sha(&sha256) {
        return None;
    }
    let min_app_version = v["minAppVersion"]
        .as_str()
        .filter(|s| valid_version(s))
        .map(str::to_string);
    let compatible = min_app_version
        .as_deref()
        .is_none_or(|m| compare_versions(env!("CARGO_PKG_VERSION"), m).is_ge());
    let strings = |field: &str, check: fn(&str) -> bool| -> Vec<String> {
        v[field]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|s| check(s))
            .take(12)
            .map(str::to_string)
            .collect()
    };
    Some(Item {
        kind,
        id,
        version,
        name: read_text(v.get("name"), 60, "name").ok()??,
        description: read_text(v.get("description"), 400, "description").ok()?,
        author: read_line(v.get("author"), 80),
        repo: v["repo"]
            .as_str()
            .filter(|r| valid_repo(r))
            .map(str::to_string),
        url,
        sha256,
        size: v["size"].as_u64(),
        min_app_version,
        colors: strings("colors", |c| {
            crate::export::hex(Some(c)).as_deref() == Some(c)
        }),
        permissions: strings("permissions", |p| {
            crate::plugins::manifest::PERMISSIONS.contains(&p)
        }),
        source: source.to_string(),
        compatible,
    })
}

/// Liest eine Liste (Datei `index.json` bzw. `finora-marketplace.json`).
pub fn parse_index(bytes: &[u8], source: &str) -> Result<(Option<String>, Vec<Item>)> {
    let v: Value = serde_json::from_slice(super::strip_bom(bytes))
        .map_err(|e| ext("marketplace_format", e.to_string()))?;
    if v["type"] != "finora-marketplace" || v["format"] != 1 {
        return Err(ext(
            "marketplace_format",
            "type muss \"finora-marketplace\" und format 1 sein",
        ));
    }
    let name = read_line(v.get("name"), 80);
    let mut items: Vec<Item> = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_ITEMS)
        .filter_map(|i| parse_item(i, source))
        .collect();
    items.dedup_by(|a, b| a.kind == b.kind && a.id == b.id);
    Ok((name, items))
}

fn client() -> Result<reqwest::Client> {
    // Weiterleitungen nur zu GitHub (Release-Downloads landen auf objects.githubusercontent.com).
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > 5 || !allowed_url(attempt.url().as_str()) {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(10))
        .redirect(policy)
        .build()
        .map_err(|e| ext("download", e.to_string()))
}

/// Lädt eine Datei, höchstens `max` Bytes.
async fn fetch(url: &str, max: usize) -> Result<Vec<u8>> {
    if !allowed_url(url) {
        return Err(ext("url", url.to_string()));
    }
    let mut res = client()?
        .get(url)
        .send()
        .await
        .map_err(|e| ext("download", e.to_string()))?;
    let status = res.status().as_u16();
    if status == 404 {
        return Err(ext("not_found", url.to_string()));
    }
    if !(200..300).contains(&status) {
        return Err(ext("download", format!("HTTP {status}")));
    }
    if res.content_length().is_some_and(|n| n as usize > max) {
        return Err(ext("too_large", url.to_string()));
    }
    let mut out = Vec::new();
    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| ext("download", e.to_string()))?
    {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            return Err(ext("too_large", url.to_string()));
        }
    }
    Ok(out)
}

/// Lädt die Liste einer Quelle. Fehler stehen im Ergebnis, damit eine kaputte
/// Quelle die anderen nicht verdeckt.
pub async fn load(repo: &str) -> Source {
    let result = async {
        let bytes = fetch(&index_url(repo), MAX_INDEX).await?;
        parse_index(&bytes, repo)
    }
    .await;
    match result {
        Ok((name, items)) => Source {
            repo: repo.to_string(),
            name,
            items,
            error: None,
        },
        Err(e) => Source {
            repo: repo.to_string(),
            name: None,
            items: Vec::new(),
            error: Some(match &e {
                crate::error::FinoraError::Extension(reason, _) => (*reason).to_string(),
                other => other.code().to_string(),
            }),
        },
    }
}

/// Prüft eine geladene Datei gegen die Angaben der Liste.
pub fn verify(item: &Item, bytes: &[u8]) -> Result<()> {
    let sha: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if sha != item.sha256 {
        return Err(ext(
            "checksum",
            format!("erwartet {}, erhalten {sha}", item.sha256),
        ));
    }
    Ok(())
}

/// Lädt die Datei eines Eintrags und prüft Größe und Prüfsumme.
pub async fn download(item: &Item) -> Result<Vec<u8>> {
    if !allowed_url(&item.url) || !valid_sha(&item.sha256) {
        return Err(ext("url", item.url.clone()));
    }
    if !item.compatible {
        return Err(ext(
            "app_version",
            item.min_app_version.clone().unwrap_or_default(),
        ));
    }
    let bytes = fetch(&item.url, item.kind.max_size()).await?;
    verify(item, &bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Die offizielle Liste im Repository passt zu den Dateien daneben.
    #[test]
    fn official_index_matches_its_files() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../marketplace/");
        let index = std::fs::read(format!("{root}index.json")).unwrap();
        let (_, items) = parse_index(&index, OFFICIAL).unwrap();
        assert!(!items.is_empty());
        for item in items {
            assert!(item.compatible, "{} braucht eine neuere App", item.id);
            assert!(allowed_url(&item.url), "{}", item.url);
            let file = item
                .url
                .split("/main/marketplace/")
                .nth(1)
                .expect("Datei liegt im Ordner marketplace/");
            let bytes = std::fs::read(format!("{root}{file}")).unwrap();
            assert_eq!(sha(&bytes), item.sha256, "Prüfsumme von {file}");
            if item.kind == Kind::Theme {
                let checked = crate::extensions::themes::check(&bytes).unwrap();
                assert_eq!(checked.theme.id, item.id);
                assert!(checked.dropped.is_empty(), "{file}: {:?}", checked.dropped);
            }
        }
    }

    #[test]
    fn repos_and_urls() {
        assert!(valid_repo("Paixent/finora"));
        assert!(!valid_repo("Paixent"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("a/.."));
        assert_eq!(
            normalize_repo("https://github.com/Paixent/finora-themes.git/").as_deref(),
            Some("Paixent/finora-themes")
        );
        assert_eq!(
            normalize_repo("github.com/a/b/tree/main").as_deref(),
            Some("a/b")
        );
        assert_eq!(normalize_repo("kein repo"), None);
        assert!(allowed_url(
            "https://raw.githubusercontent.com/Paixent/finora/main/marketplace/themes/x.json"
        ));
        assert!(allowed_url(
            "https://github.com/a/b/releases/download/v1/x.wasm"
        ));
        assert!(!allowed_url("http://raw.githubusercontent.com/a/b/x"));
        assert!(!allowed_url("https://example.com/x.json"));
        assert!(!allowed_url("https://github.com.evil.com/x"));
        assert!(!allowed_url("https://raw.githubusercontent.com/a/../x"));
        assert_eq!(index_url("paixent/FINORA"), OFFICIAL_URL);
        assert!(index_url("a/b").ends_with("/a/b/HEAD/finora-marketplace.json"));
    }

    #[test]
    fn parses_index_and_skips_bad_items() {
        let good = sha(b"x");
        let json = format!(
            r##"{{"type":"finora-marketplace","format":1,"name":"Test","items":[
            {{"kind":"theme","id":"meer","version":"1.0.0","name":{{"de":"Meer"}},
              "url":"https://raw.githubusercontent.com/a/b/main/meer.json","sha256":"{good}",
              "colors":["#0b5cad","rot"]}},
            {{"kind":"plugin","id":"p1","version":"2.0.0","name":"P","minAppVersion":"99.0.0",
              "url":"https://github.com/a/b/releases/download/v2/p1.wasm","sha256":"{good}",
              "permissions":["reports","network"]}},
            {{"kind":"language","id":"fr","version":"1.0.0","name":"Français",
              "url":"https://raw.githubusercontent.com/a/b/main/fr.json","sha256":"{good}"}},
            {{"kind":"theme","id":"böse","version":"1.0.0","name":"x","url":"https://raw.githubusercontent.com/x","sha256":"{good}"}},
            {{"kind":"theme","id":"extern","version":"1.0.0","name":"x","url":"https://example.com/x.json","sha256":"{good}"}},
            {{"kind":"theme","id":"ohne-summe","version":"1.0.0","name":"x","url":"https://raw.githubusercontent.com/x","sha256":"123"}},
            {{"kind":"widget","id":"w","version":"1.0.0","name":"x","url":"https://raw.githubusercontent.com/x","sha256":"{good}"}}
            ]}}"##
        );
        let (name, items) = parse_index(json.as_bytes(), "a/b").unwrap();
        assert_eq!(name.as_deref(), Some("Test"));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].colors, vec!["#0b5cad"]);
        assert!(items[0].compatible);
        assert!(!items[1].compatible);
        assert_eq!(items[1].permissions, vec!["reports"]);
        assert_eq!(items[2].kind, Kind::Language);
        assert!(parse_index(b"{}", "a/b").is_err());
        // Prüfsumme
        assert!(verify(&items[0], b"x").is_ok());
        assert!(verify(&items[0], b"y").is_err());
    }
}
