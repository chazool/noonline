//! Where the app keeps its files.

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(std::env::temp_dir)
}

/// `NOONLINE_CONFIG_DIR` overrides the location, for testing.
pub fn configuration() -> PathBuf {
    match std::env::var_os("NOONLINE_CONFIG_DIR") {
        Some(directory) => directory.into(),
        None => home().join("Library/Application Support/Noonline"),
    }
}

pub fn logs() -> PathBuf {
    match std::env::var_os("NOONLINE_CONFIG_DIR") {
        Some(directory) => directory.into(),
        None => home().join("Library/Logs/Noonline"),
    }
}
