//! Access PC Wellbeing needs from the OS, each with a live status and a way
//! to grant it.
//!
//! Required access is asked for during onboarding and shown again in
//! Settings > Permissions. Nothing here ever blocks the app: a missing
//! permission only limits what is recorded, and the UI explains how.

use std::path::PathBuf;

/// Which access a [`Permission`] stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionId {
    /// The bundled GNOME Shell extension that reports the focused app.
    ShellExtension,
    /// The bundled KWin script that reports the focused app on KDE Plasma.
    KwinScript,
    /// Starting at login, so tracking covers the whole day.
    Autostart,
    /// Showing break reminders as desktop notifications (Windows and macOS,
    /// where the user can turn them off per app).
    Notifications,
    /// Reading window titles (macOS, where it takes the Accessibility
    /// permission). Only needed while title recording is on.
    WindowTitles,
}

impl PermissionId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ShellExtension => "shellExtension",
            Self::KwinScript => "kwinScript",
            Self::Autostart => "autostart",
            Self::Notifications => "notifications",
            Self::WindowTitles => "windowTitles",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "shellExtension" => Some(Self::ShellExtension),
            "kwinScript" => Some(Self::KwinScript),
            "autostart" => Some(Self::Autostart),
            "notifications" => Some(Self::Notifications),
            "windowTitles" => Some(Self::WindowTitles),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionStatus {
    Granted,
    Missing,
    /// Granted, but it only takes effect after logging out and back in.
    NeedsRelogin,
}

impl PermissionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Missing => "missing",
            Self::NeedsRelogin => "needsRelogin",
        }
    }
}

/// Granting or revoking failed; the message is shown to the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PermissionError(pub String);

impl From<std::io::Error> for PermissionError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

pub trait Permission: Send + Sync {
    fn id(&self) -> PermissionId;
    /// Checks the current state. Never prompts and never fails: anything
    /// that cannot be checked reads as missing.
    fn status(&self) -> PermissionStatus;
    /// Grants the access, prompting the user if the OS requires it, and
    /// returns the resulting status.
    fn request(&self) -> Result<PermissionStatus, PermissionError>;
    /// Takes the access away again, where the user may turn it off in the
    /// app (Start at login).
    fn revoke(&self) -> Result<(), PermissionError> {
        Err(PermissionError(format!(
            "{} cannot be turned off from PC Wellbeing",
            self.id().as_str()
        )))
    }
    /// Whether this access only matters while window titles are recorded,
    /// so it is listed only then.
    fn only_with_titles(&self) -> bool {
        false
    }
}

/// What the permissions need to know about the installed app.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// The Shell extension shipped with the app, if it is bundled.
    pub extension_dir: Option<PathBuf>,
    /// The KWin script shipped with the app, if it is bundled.
    pub kwin_script_dir: Option<PathBuf>,
    /// The program to start at login.
    pub executable: PathBuf,
}

impl Context {
    /// The running program, or the AppImage it was started from, since an
    /// AppImage's program lives in a temporary mount.
    pub fn current_executable() -> std::io::Result<PathBuf> {
        match running_appimage() {
            Some(appimage) => Ok(appimage),
            None => std::env::current_exe(),
        }
    }
}

/// The AppImage the app was started from, which its runtime names in
/// `APPIMAGE`.
pub fn running_appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The command-line flag the login entry starts the app with, so it starts
/// hidden in the tray.
pub const AUTOSTART_FLAG: &str = "--autostart";

/// The permissions this OS needs, in the order they are shown. On Linux the
/// focus helper depends on the desktop: a Shell extension on GNOME, a KWin
/// script on KDE Plasma.
#[cfg(target_os = "linux")]
pub fn system_permissions(context: &Context) -> Vec<Box<dyn Permission>> {
    use crate::platform::kde_session::KwinScript;
    use crate::platform::linux_focus::Desktop;
    use crate::platform::linux_session::{Autostart, ShellExtension};
    let focus: Box<dyn Permission> = match Desktop::current() {
        Desktop::Kde => Box::new(KwinScript::new(context.kwin_script_dir.clone())),
        Desktop::Gnome | Desktop::Other => {
            Box::new(ShellExtension::new(context.extension_dir.clone()))
        }
    };
    vec![focus, Box::new(Autostart::new(context.executable.clone()))]
}

#[cfg(windows)]
pub fn system_permissions(context: &Context) -> Vec<Box<dyn Permission>> {
    use crate::platform::windows_session::{Autostart, Notifications};
    vec![
        Box::new(Notifications),
        Box::new(Autostart::new(context.executable.clone())),
    ]
}

#[cfg(target_os = "macos")]
pub fn system_permissions(_context: &Context) -> Vec<Box<dyn Permission>> {
    use crate::platform::macos_session::{Autostart, Notifications, WindowTitles};
    vec![
        Box::new(Notifications),
        Box::new(Autostart),
        Box::new(WindowTitles),
    ]
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn system_permissions(_context: &Context) -> Vec<Box<dyn Permission>> {
    Vec::new()
}

/// Whether the desktop shows tray icons. Without one, closing the window
/// minimizes it instead of hiding it, and Quit lives in the app menu.
#[cfg(target_os = "linux")]
pub fn has_tray() -> bool {
    crate::platform::linux_session::has_tray()
}

#[cfg(not(target_os = "linux"))]
pub fn has_tray() -> bool {
    true
}
