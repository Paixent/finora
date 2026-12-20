//! Claude Code im Terminal als KI-Anbieter. Finora startet `claude -p` ohne
//! Werkzeuge, reicht die Anfrage über die Standardeingabe weiter und liest die
//! JSON-Antwort. Es gilt die Anmeldung von Claude Code (z. B. ein Claude-Abo).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::error::{FinoraError, Result};

const TIMEOUT: Duration = Duration::from_secs(300);

/// Kurze Systemanweisung ohne Zeilenumbrüche und Anführungszeichen: sie geht als
/// Kommandozeilenargument mit, die ausführliche Anweisung steht in der Eingabe.
const CLI_SYSTEM: &str = "You classify bank transactions. Follow the instructions at the start of the user message exactly and answer only with JSON.";

fn ai(reason: &'static str, msg: impl Into<String>) -> FinoraError {
    FinoraError::Ai(reason, msg.into())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub path: String,
    pub version: String,
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["claude.exe", "claude.cmd", "claude.bat"]
    } else {
        &["claude"]
    }
}

/// Orte, an denen die Installationsprogramme `claude` ablegen. Programme mit
/// Fenster bekommen unter macOS nicht den PATH der Shell, darum die feste Liste.
fn candidates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(h) = home() {
        dirs.push(h.join(".local").join("bin"));
        dirs.push(h.join(".claude").join("local"));
        dirs.push(h.join(".npm-global").join("bin"));
        dirs.push(h.join(".volta").join("bin"));
        dirs.push(h.join(".bun").join("bin"));
        if let Ok(entries) = std::fs::read_dir(h.join(".nvm").join("versions").join("node")) {
            for e in entries.flatten() {
                dirs.push(e.path().join("bin"));
            }
        }
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
    }
    let mut out = Vec::new();
    for d in dirs {
        for n in names() {
            out.push(d.join(n));
        }
    }
    out
}

/// Findet `claude`: zuerst der eingestellte Pfad, dann die üblichen Orte.
pub fn find(custom: &str) -> Result<PathBuf> {
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(ai("cli_missing", format!("{custom} nicht gefunden")))
        };
    }
    candidates()
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| ai("cli_missing", "claude nicht gefunden"))
}

/// Batch-Dateien (npm unter Windows) vertragen keine Sonderzeichen in Argumenten.
fn is_batch(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    // Skripte mit `#!/usr/bin/env node` brauchen node im PATH, auch wenn Finora
    // ohne den PATH der Shell gestartet wurde.
    let mut dirs: Vec<PathBuf> = path.parent().map(Path::to_path_buf).into_iter().collect();
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    if !cfg!(windows) {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        cmd.env("PATH", joined);
    }
    // Ohne Projektordner: keine CLAUDE.md und keine Projekteinstellungen.
    cmd.current_dir(std::env::temp_dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Kein schwarzes Konsolenfenster aufblitzen lassen.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

struct Output {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Startet den Befehl, schreibt `input` in die Standardeingabe und wartet höchstens `timeout`.
fn run_with_timeout(mut cmd: Command, input: &str, timeout: Duration) -> Result<Output> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| ai("cli_missing", e.to_string()))?;
    let mut stdin = child.stdin.take();
    let input = input.to_string();
    let writer = std::thread::spawn(move || {
        if let Some(s) = stdin.as_mut() {
            let _ = s.write_all(input.as_bytes());
        }
        drop(stdin);
    });
    let read = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = child.stdout.take().map(|s| read(Box::new(s)));
    let err = child.stderr.take().map(|s| read(Box::new(s)));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ai(
                "timeout",
                "Claude Code hat nicht rechtzeitig geantwortet",
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let _ = writer.join();
    Ok(Output {
        code: status.code(),
        stdout: out.and_then(|h| h.join().ok()).unwrap_or_default(),
        stderr: err.and_then(|h| h.join().ok()).unwrap_or_default(),
    })
}

/// Prüft, ob Claude Code da ist, und liefert die Version.
pub fn probe(custom: &str) -> Result<Probe> {
    let path = find(custom)?;
    let mut cmd = command(&path);
    cmd.arg("--version");
    let out = run_with_timeout(cmd, "", Duration::from_secs(20))?;
    if out.code != Some(0) {
        return Err(ai("cli_failed", out.stderr.trim().to_string()));
    }
    Ok(Probe {
        path: path.display().to_string(),
        version: out.stdout.trim().to_string(),
    })
}

/// Stellt eine Anfrage und gibt den Antworttext (JSON nach `schema`) zurück.
pub fn run_with_schema(
    custom: &str,
    model: &str,
    system: &str,
    payload: &str,
    schema: &serde_json::Value,
) -> Result<String> {
    let path = find(custom)?;
    let mut cmd = command(&path);
    cmd.args([
        "-p",
        "--output-format",
        "json",
        "--tools",
        "",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--system-prompt",
        CLI_SYSTEM,
    ]);
    if !is_batch(&path) {
        cmd.arg("--json-schema").arg(schema.to_string());
    }
    if !model.is_empty() {
        cmd.arg("--model").arg(model);
    }
    let input = format!("{system}\n\n---\n\n{payload}");
    let out = run_with_timeout(cmd, &input, TIMEOUT)?;
    interpret(&out.stdout, &out.stderr, out.code)
}

/// Liest die Ausgabe von `claude -p --output-format json`.
fn interpret(stdout: &str, stderr: &str, code: Option<i32>) -> Result<String> {
    let v: Value = match serde_json::from_str(stdout.trim()) {
        Ok(v) => v,
        Err(_) => {
            let msg = if stderr.trim().is_empty() {
                stdout
            } else {
                stderr
            };
            return Err(ai(
                "cli_failed",
                msg.trim().chars().take(500).collect::<String>(),
            ));
        }
    };
    let result_text = v["result"].as_str().unwrap_or("").to_string();
    if v["is_error"].as_bool() == Some(true) || code.is_some_and(|c| c != 0) {
        let msg = if result_text.is_empty() {
            stderr.trim().to_string()
        } else {
            result_text
        };
        let lower = msg.to_lowercase();
        let reason =
            if lower.contains("login") || lower.contains("api key") || lower.contains("auth") {
                "auth"
            } else if lower.contains("limit") {
                "rate_limit"
            } else {
                "cli_failed"
            };
        return Err(ai(reason, msg.chars().take(500).collect::<String>()));
    }
    if let Some(structured) = v.get("structured_output").filter(|s| s.is_object()) {
        return Ok(structured.to_string());
    }
    if result_text.trim().is_empty() {
        return Err(ai("response", "leere Antwort"));
    }
    Ok(result_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::suggest::answer_schema;

    #[test]
    fn reads_cli_output() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"suggestions":[]}}"#;
        assert_eq!(interpret(ok, "", Some(0)).unwrap(), r#"{"suggestions":[]}"#);
        let text =
            r#"{"type":"result","is_error":false,"result":"```json\n{\"suggestions\":[]}\n```"}"#;
        assert!(
            interpret(text, "", Some(0))
                .unwrap()
                .contains("suggestions")
        );
        let login =
            r#"{"type":"result","is_error":true,"result":"Invalid API key · Please run /login"}"#;
        assert!(matches!(
            interpret(login, "", Some(1)),
            Err(FinoraError::Ai("auth", _))
        ));
        assert!(matches!(
            interpret("", "command not found", Some(127)),
            Err(FinoraError::Ai("cli_failed", _))
        ));
    }

    #[test]
    fn custom_path_must_exist() {
        assert!(matches!(
            find("/gibt/es/nicht/claude"),
            Err(FinoraError::Ai("cli_missing", _))
        ));
        assert!(is_batch(Path::new(
            r"C:\Users\x\AppData\Roaming\npm\claude.cmd"
        )));
        assert!(!is_batch(Path::new("/usr/local/bin/claude")));
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_fake_cli() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("claude");
        std::fs::write(
            &script,
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo '9.9.9 (Claude Code)'; exit 0; fi\ncat > /dev/null\necho '{\"type\":\"result\",\"is_error\":false,\"result\":\"\",\"structured_output\":{\"suggestions\":[{\"item\":1,\"category\":\"c1\",\"confidence\":\"high\",\"ruleField\":\"none\",\"rulePattern\":\"\"}]}}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = script.display().to_string();
        assert_eq!(probe(&path).unwrap().version, "9.9.9 (Claude Code)");
        let text = run_with_schema(&path, "", "Anweisung", "{}", &answer_schema()).unwrap();
        assert!(text.contains("\"c1\""));
    }
}
