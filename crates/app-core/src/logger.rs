//! Plain-text daily log files in the logs directory.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;

/// A small append-only logger writing `logs/appstore-YYYY-MM-DD.txt`.
#[derive(Clone, Debug)]
pub struct Logger {
    log_dir: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl Logger {
    pub fn new(log_dir: impl Into<PathBuf>) -> Self {
        Self {
            log_dir: log_dir.into(),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn log_dir(&self) -> &Path {
        &self.log_dir
    }

    pub fn info(&self, message: impl AsRef<str>) {
        self.write("INFO", message.as_ref());
    }

    pub fn warn(&self, message: impl AsRef<str>) {
        self.write("WARN", message.as_ref());
    }

    pub fn error(&self, message: impl AsRef<str>) {
        self.write("ERROR", message.as_ref());
    }

    fn write(&self, level: &str, message: &str) {
        let now = Utc::now();
        let file = self
            .log_dir
            .join(format!("appstore-{}.txt", now.format("%Y-%m-%d")));
        // Keep each entry on one line so the text log is easy to scan and parse.
        let clean = message.replace(['\r', '\n'], " | ");
        let line = format!("{} [{level}] {clean}\n", now.format("%Y-%m-%dT%H:%M:%SZ"));

        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(err) = fs::create_dir_all(&self.log_dir) {
            eprintln!("appstore: could not create log directory: {err}");
            return;
        }
        match OpenOptions::new().create(true).append(true).open(&file) {
            Ok(mut handle) => {
                if let Err(err) = handle.write_all(line.as_bytes()) {
                    eprintln!("appstore: could not write log: {err}");
                }
            }
            Err(err) => eprintln!("appstore: could not open log file: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_plain_text_daily_log() {
        let dir = tempfile::tempdir().unwrap();
        let logger = Logger::new(dir.path());
        logger.info("hello\nworld");
        logger.error("something failed");
        let file = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .find(|entry| entry.file_name().to_string_lossy().starts_with("appstore-"))
            .expect("log file should exist");
        let text = fs::read_to_string(file.path()).unwrap();
        assert!(text.contains("[INFO] hello | world"));
        assert!(text.contains("[ERROR] something failed"));
        assert!(file.path().extension().and_then(|ext| ext.to_str()) == Some("txt"));
    }
}
