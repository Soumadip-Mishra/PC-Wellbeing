//! Only one tracker may write to a database at a time; two would count every
//! minute twice. The desktop app and `pcw-cli track` both take this lock
//! before tracking.
//!
//! The lock is an advisory file lock next to the database. The OS releases
//! it when the holder exits for any reason, including a crash or `kill -9`,
//! so a stale lock can never block tracking.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

/// Held while tracking; dropping it releases the lock.
#[derive(Debug)]
pub struct TrackerLock {
    _file: File,
}

impl TrackerLock {
    /// Takes the tracker lock for the database at `db_path`. Returns
    /// `Ok(None)` when another process already holds it.
    pub fn try_acquire(db_path: &Path) -> io::Result<Option<Self>> {
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(lock_path(db_path))?;
        // Also tighten a lock file left by an older version.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

/// `pcw.db` locks through `pcw.db.lock`.
fn lock_path(db_path: &Path) -> PathBuf {
    let mut name = db_path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_holder_at_a_time() {
        let dir = std::env::temp_dir().join(format!(
            "pcw-lock-test-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("pcw.db");

        let first = TrackerLock::try_acquire(&db).unwrap();
        assert!(first.is_some());
        assert!(TrackerLock::try_acquire(&db).unwrap().is_none());
        drop(first);
        assert!(TrackerLock::try_acquire(&db).unwrap().is_some());
        assert!(dir.join("pcw.db.lock").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("pcw.db.lock"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
