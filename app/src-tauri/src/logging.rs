//! A small rotating log for testers, in the data folder's `logs` directory.
//!
//! The log holds lifecycle events and errors only: never window titles, and
//! no app names. `pcw.log` rotates to `pcw.log.1` at [`MAX_FILE_BYTES`], so
//! the two files together stay under about 5 MB. Every line also goes to
//! stderr for development.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use jiff::Timestamp;

/// Each of the two files stays under this size.
const MAX_FILE_BYTES: u64 = 2_500_000;
const FILE_NAME: &str = "pcw.log";
const ROTATED_NAME: &str = "pcw.log.1";

struct Log {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

#[derive(Clone, Copy, Debug)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Starts writing to `dir`. Before this, lines go to stderr only.
pub fn init(dir: PathBuf) {
    let path = dir.join(FILE_NAME);
    let (file, size) = match open(&path) {
        Ok(file) => {
            let size = file.metadata().map_or(0, |m| m.len());
            (Some(file), size)
        }
        Err(e) => {
            eprintln!("Could not open the log file {}: {e}", path.display());
            (None, 0)
        }
    };
    let _ = LOG.set(Mutex::new(Log { dir, file, size }));
}

pub fn write(level: Level, message: &str) {
    let line = format!("{} {} {message}\n", Timestamp::now(), level.as_str());
    eprint!("{line}");
    let Some(log) = LOG.get() else {
        return;
    };
    crate::lock(log).append(&line, MAX_FILE_BYTES);
}

impl Log {
    /// Appends `line`, first moving a file that would grow past `max` to
    /// the rotated name, which replaces the older rotated file.
    fn append(&mut self, line: &str, max: u64) {
        if self.size + line.len() as u64 > max {
            self.file = None;
            let current = self.dir.join(FILE_NAME);
            let _ = fs::rename(&current, self.dir.join(ROTATED_NAME));
            self.file = open(&current).ok();
            self.size = 0;
        }
        if let Some(file) = &mut self.file
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.size += line.len() as u64;
        }
    }
}

/// Both log files, oldest lines first, for Export logs.
pub fn contents() -> io::Result<Vec<u8>> {
    let Some(log) = LOG.get() else {
        return Ok(Vec::new());
    };
    let log = crate::lock(log);
    let mut out = Vec::new();
    for name in [ROTATED_NAME, FILE_NAME] {
        match fs::read(log.dir.join(name)) {
            Ok(bytes) => out.extend(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// Empties both files, for Delete all data.
pub fn clear() -> io::Result<()> {
    let Some(log) = LOG.get() else {
        return Ok(());
    };
    let mut log = crate::lock(log);
    log.file = None;
    match fs::remove_file(log.dir.join(ROTATED_NAME)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let current = log.dir.join(FILE_NAME);
    fs::write(&current, b"")?;
    log.file = Some(open(&current)?);
    log.size = 0;
    Ok(())
}

macro_rules! log_info {
    ($($arg:tt)*) => { $crate::logging::write($crate::logging::Level::Info, &format!($($arg)*)) };
}
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::logging::write($crate::logging::Level::Warn, &format!($($arg)*)) };
}
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::logging::write($crate::logging::Level::Error, &format!($($arg)*)) };
}
pub(crate) use {log_error, log_info, log_warn};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_into_two_files_of_bounded_size() {
        let dir = std::env::temp_dir().join(format!(
            "pcw-log-test-{}-{}",
            std::process::id(),
            Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut log = Log {
            file: Some(open(&dir.join(FILE_NAME)).unwrap()),
            dir: dir.clone(),
            size: 0,
        };
        for i in 0..10 {
            log.append(&format!("line {i}\n"), 20);
        }
        let current = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        let rotated = fs::read_to_string(dir.join(ROTATED_NAME)).unwrap();
        assert_eq!(current, "line 8\nline 9\n");
        assert_eq!(rotated, "line 6\nline 7\n");
        fs::remove_dir_all(&dir).unwrap();
    }
}
