//! Reading and writing configuration files.

use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::config::{Config, Invalid};

/// 100 clocks need about 40 KB.
const MAX_FILE_SIZE: u64 = 1024 * 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    TooLarge,
    Invalid(Invalid),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "The file could not be read or written ({e})."),
            Self::TooLarge => write!(f, "The file is too large to be a Noonline configuration."),
            Self::Invalid(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Existing(Config),
    /// Nothing saved yet.
    Missing,
    /// The saved file could not be used; it was kept at this path.
    SetAside(Option<PathBuf>),
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(directory: impl Into<PathBuf>) -> Store {
        Store { path: directory.into().join("config.json") }
    }

    /// Never fails: an unusable file is moved aside so it is not overwritten.
    pub fn load(&self) -> Loaded {
        match read(&self.path) {
            Ok(config) => Loaded::Existing(config),
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => Loaded::Missing,
            Err(error) => {
                // The reason may quote the file, so it stays out of the log.
                drop(error);
                tracing::error!("saved configuration is unusable; setting it aside");
                let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S%3f");
                let aside = self.path.with_file_name(format!("config.invalid-{stamp}.json"));
                Loaded::SetAside(fs::rename(&self.path, &aside).ok().map(|()| aside))
            }
        }
    }

    pub fn save(&self, config: &Config) -> Result<(), Error> {
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory)?;
        }
        write(&self.path, config)
    }
}

/// Reads and fully validates a configuration file.
pub fn read(path: &Path) -> Result<Config, Error> {
    let mut json = String::new();
    // Read one byte past the limit to detect oversized files without trusting
    // the reported size.
    let length = fs::File::open(path)?.take(MAX_FILE_SIZE + 1).read_to_string(&mut json);
    match length {
        Ok(n) if n as u64 > MAX_FILE_SIZE => Err(Error::TooLarge),
        Ok(_) => Config::from_json(&json).map_err(Error::Invalid),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            Err(Error::Invalid(Invalid::Syntax("not UTF-8 text".into())))
        }
        Err(e) => Err(e.into()),
    }
}

/// Writes through a temporary file, so a crash never leaves half a file.
pub fn write(path: &Path, config: &Config) -> Result<(), Error> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(config.to_json().as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    Ok(result?)
}
