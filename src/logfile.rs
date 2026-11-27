use std::{fs::OpenOptions, io::Write, path::PathBuf, sync::OnceLock};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init(path: PathBuf) {
    let _ = LOG_PATH.set(path);
}

/// Appends a line to the log. The app has no console, so this is where
/// non-fatal problems are recorded. Logging itself must never crash the app.
pub fn write(message: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{seconds}] {message}");
    }
}
