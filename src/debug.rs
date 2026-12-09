//! Diagnostics while the guns are being looked into: what the client sends and what the server makes of it, one
//! line each, in `gunworks-debug.txt` in the game folder. Starts afresh past 512 KB.
use std::io::Write;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static FILE: Mutex<()> = Mutex::new(());

pub fn note(line: impl AsRef<str>) {
    let _guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = std::env::current_dir().unwrap_or_default().join("gunworks-debug.txt");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{ms} {}", line.as_ref());
    }
}
