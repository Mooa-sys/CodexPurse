use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

struct DiagnoseState {
    file: Mutex<File>,
}

static DIAGNOSE_STATE: OnceLock<DiagnoseState> = OnceLock::new();

pub fn init() -> Result<PathBuf, String> {
    init_mode(false)
}
pub fn init_mode(demo: bool) -> Result<PathBuf, String> {
    let dir = crate::settings::directory();
    std::fs::create_dir_all(&dir).map_err(|_| "diagnostic directory unavailable".to_owned())?;
    let path = dir.join(if demo {
        "demo-diagnostic.log"
    } else {
        "diagnostic.log"
    });
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Unable to open diagnostic log file {}: {e}", path.display()))?;

    let _ = DIAGNOSE_STATE.set(DiagnoseState {
        file: Mutex::new(file),
    });

    log("diagnostic logging enabled");
    Ok(path)
}

pub fn is_enabled() -> bool {
    DIAGNOSE_STATE.get().is_some()
}

pub fn log(message: impl AsRef<str>) {
    let Some(state) = DIAGNOSE_STATE.get() else {
        return;
    };

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    if let Ok(mut file) = state.file.lock() {
        let message = sanitize(message.as_ref());
        let line = format!("[{timestamp}] {message}\n");
        let _ = write_bounded(&mut *file, line.as_bytes());
        let _ = file.flush();
    }
}

pub fn log_error(context: &str, error: impl std::fmt::Display) {
    log(format!("{context}: {error}"));
}

const LIMIT: u64 = 1024 * 1024;
fn write_bounded(file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
    if file.metadata()?.len() + bytes.len() as u64 > LIMIT {
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(b"diagnostic ring reset: older entries discarded\n")?;
    }
    file.write_all(bytes)
}
fn sanitize(message: &str) -> String {
    let lower = message.to_ascii_lowercase();
    if [
        "token",
        "bearer",
        "authorization",
        "password",
        "prompt",
        "command=",
        "response=",
        "args=",
        "credential",
        "api_key",
        "eyj",
        "sk-",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return "[sensitive diagnostic omitted]".into();
    }
    message
        .split_whitespace()
        .map(|s| {
            if s.contains(":\\") || s.contains(":/") || s.contains('@') || s.starts_with("\\\\") {
                "[private]"
            } else {
                s
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1024)
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privacy_and_cap() {
        for secret in [
            "args=secret",
            "Bearer abc",
            "access_token=abc",
            "prompt=private",
            "credential=private",
        ] {
            assert!(!sanitize(secret).contains("private"));
            assert!(sanitize(secret).contains("omitted"));
        }
        assert!(!sanitize(r"executable=C:\Users\Alice\app.exe mail=a@b.test").contains("Alice"));
        let p = std::env::temp_dir().join(format!("purse-log-test-{}", std::process::id()));
        let mut f = File::create(&p).unwrap();
        for _ in 0..3000 {
            write_bounded(&mut f, &[b'x'; 1024]).unwrap();
        }
        assert!(f.metadata().unwrap().len() <= LIMIT);
        drop(f);
        std::fs::remove_file(p).unwrap();
    }
}
