//! Datei-Schlüsselspeicher für Systeme ohne unterstützten Systemspeicher.
//! Nur für Entwicklung und automatische Tests gedacht, nicht für den Alltag.

use std::fs;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::error::Result;

pub const KIND: &str = "file";

fn path(dir: &Path) -> PathBuf {
    dir.join("dev-keystore.key")
}

pub fn store(dir: &Path, secret: &[u8]) -> Result<()> {
    fs::create_dir_all(dir)?;
    let p = path(dir);
    fs::write(&p, secret)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn load(dir: &Path) -> Result<Option<Zeroizing<Vec<u8>>>> {
    match fs::read(path(dir)) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn delete(dir: &Path) -> Result<()> {
    match fs::remove_file(path(dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
