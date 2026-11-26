//! Where PC Wellbeing keeps its files. The desktop app and `pcw-cli` use the
//! same paths, so both read and write one database per OS user.

use std::io;
use std::path::{Path, PathBuf};

/// The per-user data folder, `$XDG_DATA_HOME/pc-wellbeing` (by default
/// `~/.local/share/pc-wellbeing`), created with mode 0700 if missing.
pub fn data_dir() -> io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data_home = match var("XDG_DATA_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = var("HOME").ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "neither XDG_DATA_HOME nor HOME is set",
                )
            })?;
            PathBuf::from(home).join(".local/share")
        }
    };
    let dir = data_home.join("pc-wellbeing");
    create_private_dir(&dir)?;
    Ok(dir)
}

/// The default database file inside [`data_dir`].
pub fn default_db_path() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("pcw.db"))
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)
}
