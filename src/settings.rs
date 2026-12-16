//! IntelliQ settings. Never reads or writes upstream/Codex configuration.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub schema: u32,
    pub theme: u8,
    pub reduced: bool,
    pub preferred_x: Option<i32>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: 1,
            theme: 0,
            reduced: false,
            preferred_x: None,
        }
    }
}
pub fn directory() -> PathBuf {
    std::env::var_os("INTELLIQ_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("IntelliQ")
        })
}
pub fn path(demo: bool) -> PathBuf {
    directory().join(if demo {
        "demo-v1.json"
    } else {
        "settings-v1.json"
    })
}
pub fn load(path: &Path) -> (Settings, bool) {
    let bytes = match fs::File::open(path).and_then(|f| {
        let mut b = Vec::new();
        f.take(16385).read_to_end(&mut b)?;
        Ok(b)
    }) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), true),
        Err(_) => {
            crate::diagnose::log("settings read_failed");
            return (Settings::default(), false);
        }
    };
    // Do not overwrite settings from a future version on rollback.
    if serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|v| v.get("schema").and_then(|s| s.as_u64()))
        .is_some_and(|v| v != 1)
    {
        crate::diagnose::log("settings unsupported_schema read_only");
        return (Settings::default(), false);
    }
    if bytes.len() <= 16384 {
        if let Ok(value) = serde_json::from_slice::<Settings>(&bytes) {
            if value.schema == 1 && value.theme <= 2 {
                return (value, true);
            }
        }
    }
    let recovered = fs::rename(path, path.with_extension("corrupt.json")).is_ok();
    crate::diagnose::log(if recovered {
        "settings corrupt_quarantined defaults_loaded"
    } else {
        "settings corrupt_quarantine_failed read_only"
    });
    (Settings::default(), recovered)
}
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?;
    let temporary = path.with_extension("tmp");
    let bytes = serde_json::to_vec_pretty(settings)?;
    let mut file = fs::File::create(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_corruption_future_schema_and_failed_write() {
        let dir = std::env::temp_dir().join(format!("purse-settings-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let s = Settings {
            theme: 2,
            reduced: true,
            preferred_x: Some(-500),
            ..Default::default()
        };
        save(&p, &s).unwrap();
        save(&p, &s).unwrap();
        assert_eq!(load(&p), (s, true));
        fs::write(&p, b"broken credential=fixture").unwrap();
        assert_eq!(load(&p), (Settings::default(), true));
        assert!(p.with_extension("corrupt.json").exists());
        fs::write(&p, br#"{"schema":99}"#).unwrap();
        assert!(!load(&p).1);
        assert!(save(&p.join("child"), &Settings::default()).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
