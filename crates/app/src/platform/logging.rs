//! Log file set-up. Logs never contain clock names or chosen locations.

use std::fs::{self, OpenOptions};
use std::sync::Mutex;

use tracing::Level;

const MAX_SIZE: u64 = 512 * 1024;

/// Failure to open the log is not a reason to stop, so this never fails.
pub fn start() {
    let directory = super::paths::logs();
    let path = directory.join("noonline.log");
    let _ = fs::create_dir_all(&directory);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, directory.join("noonline.previous.log"));
    }
    let level = std::env::var("NOONLINE_LOG").ok().and_then(|l| l.parse().ok()).unwrap_or(Level::INFO);
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(path) {
        tracing_subscriber::fmt().with_max_level(level).with_ansi(false).with_writer(Mutex::new(file)).init();
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("{info}");
        default_hook(info);
    }));
}
