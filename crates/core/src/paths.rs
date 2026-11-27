//! Where PC Wellbeing keeps its files. The desktop app and `pcw-cli` use the
//! same paths, so both read and write one database per OS user.

use std::io;
use std::path::{Path, PathBuf};

/// The per-user data folder, created if missing: on Windows
/// `%LOCALAPPDATA%\pc-wellbeing`, on macOS
/// `~/Library/Application Support/pc-wellbeing`, elsewhere
/// `$XDG_DATA_HOME/pc-wellbeing` (by default `~/.local/share/pc-wellbeing`).
/// On macOS and Linux it gets mode 0700.
///
/// The Windows folder is not the one Tauri names after the app identifier,
/// so the uninstaller's "delete app data" option leaves the history alone.
pub fn data_dir() -> io::Result<PathBuf> {
    let dir = data_root()?.join("pc-wellbeing");
    create_private_dir(&dir)?;
    Ok(dir)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn data_root() -> io::Result<PathBuf> {
    data_home()
}

/// `~/Library/Application Support`, where macOS apps keep their data. Not
/// the folder named after the bundle identifier, so the history is easy to
/// find and shared with `pcw-cli`.
#[cfg(target_os = "macos")]
fn data_root() -> io::Result<PathBuf> {
    Ok(home()?.join("Library").join("Application Support"))
}

/// `$HOME`, which must be set.
#[cfg(not(windows))]
fn home() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
}

/// `%LOCALAPPDATA%`, which only the user can read by default. Local rather
/// than roaming, since the history describes this computer.
#[cfg(windows)]
fn data_root() -> io::Result<PathBuf> {
    absolute_env("LOCALAPPDATA")
        .or_else(|| absolute_env("USERPROFILE").map(|home| home.join("AppData").join("Local")))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "neither LOCALAPPDATA nor USERPROFILE is set",
            )
        })
}

/// `$XDG_DATA_HOME`, by default `~/.local/share`.
#[cfg(not(windows))]
pub fn data_home() -> io::Result<PathBuf> {
    xdg_dir("XDG_DATA_HOME", ".local/share")
}

/// `$XDG_CONFIG_HOME`, by default `~/.config`.
#[cfg(not(windows))]
pub fn config_home() -> io::Result<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config")
}

/// The folder for rotating logs inside [`data_dir`], created if missing.
pub fn log_dir() -> io::Result<PathBuf> {
    let dir = data_dir()?.join("logs");
    create_private_dir(&dir)?;
    Ok(dir)
}

/// The environment variable `var` when it holds an absolute path.
fn absolute_env(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
}

/// `$var` when set to an absolute path, as the XDG spec asks, otherwise
/// `$HOME/default`.
#[cfg(not(windows))]
fn xdg_dir(var: &str, default: &str) -> io::Result<PathBuf> {
    if let Some(dir) = absolute_env(var) {
        return Ok(dir);
    }
    let home = home().map_err(|_| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("neither {var} nor HOME is set"),
        )
    })?;
    Ok(home.join(default))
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
