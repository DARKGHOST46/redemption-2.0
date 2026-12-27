//! Atomic file persistence helpers so sudden crashes or power cuts never leave truncated configs.

use crate::config::Config;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML decode error: {0}")]
    TomlDecode(#[from] toml::de::Error),
    #[error("TOML encode error: {0}")]
    TomlEncode(#[from] toml::ser::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writes `bytes` to a sibling temp file, fsyncs it, then atomically renames it onto `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let tmp = temp_sibling(path);
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);

    if let Err(err) = fs::rename(&tmp, path) {
        // On Windows, `rename` fails if the destination exists in older semantics; fall back cleanly.
        if path.exists() {
            fs::remove_file(path)?;
            fs::rename(&tmp, path)?;
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(StoreError::Io(err));
        }
    }
    Ok(())
}

fn temp_sibling(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp.{}", std::process::id()));
    path.with_file_name(name)
}

pub fn save_config(path: &Path, config: &Config) -> Result<(), StoreError> {
    let encoded = config.to_toml()?;
    write_atomic(path, encoded.as_bytes())
}

pub fn load_config(path: &Path) -> Result<Config, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Config::from_toml(&text)?),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(err) => Err(StoreError::Io(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_config_save_and_load() {
        let dir = std::env::temp_dir().join(format!("velvet-core-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");

        let mut cfg = Config::default();
        cfg.bar.squircle_radius = 22.0;
        save_config(&path, &cfg).expect("save config");
        assert!(!temp_sibling(&path).exists());

        let loaded = load_config(&path).expect("load config");
        assert_eq!(loaded, cfg);

        let missing = load_config(&dir.join("missing.toml")).expect("missing returns default");
        assert_eq!(missing, Config::default());

        let _ = fs::remove_dir_all(&dir);
    }
}
