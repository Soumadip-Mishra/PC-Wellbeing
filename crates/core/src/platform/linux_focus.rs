//! The Linux focus source: the GNOME or KDE backend, whichever desktop the
//! session runs.

use std::time::Duration;

use super::gnome::Gnome;
use super::kde::Kde;
use super::{Platform, PlatformError, Window};

/// The desktop the session runs, which decides how the focused app is
/// found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
    /// Anything else. It gets the GNOME backend, which reports that the
    /// focused app is unavailable.
    Other,
}

impl Desktop {
    /// The running desktop, from `XDG_CURRENT_DESKTOP`, or Plasma's own
    /// `KDE_FULL_SESSION` when that is unset.
    pub fn current() -> Self {
        let var = |name| std::env::var(name).ok();
        Self::detect(
            var("XDG_CURRENT_DESKTOP").as_deref(),
            var("KDE_FULL_SESSION").as_deref(),
        )
    }

    fn detect(current_desktop: Option<&str>, kde_full_session: Option<&str>) -> Self {
        // A colon-separated list, such as `ubuntu:GNOME` or `KDE`.
        for name in current_desktop.unwrap_or_default().split(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "kde" => return Self::Kde,
                "gnome" | "gnome-classic" => return Self::Gnome,
                _ => {}
            }
        }
        if kde_full_session == Some("true") {
            return Self::Kde;
        }
        Self::Other
    }
}

pub enum LinuxFocus {
    Gnome(Gnome),
    Kde(Kde),
}

impl LinuxFocus {
    /// Connects the backend for the running desktop.
    pub fn connect() -> Result<Self, PlatformError> {
        Ok(match Desktop::current() {
            Desktop::Kde => Self::Kde(Kde::connect()?),
            Desktop::Gnome | Desktop::Other => Self::Gnome(Gnome::connect()?),
        })
    }

    fn inner(&mut self) -> &mut dyn Platform {
        match self {
            Self::Gnome(p) => p,
            Self::Kde(p) => p,
        }
    }
}

impl Platform for LinuxFocus {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        self.inner().focused_window()
    }

    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        self.inner().idle_time()
    }

    fn locked(&mut self) -> Result<bool, PlatformError> {
        self.inner().locked()
    }

    fn keeps_awake(&mut self, window: &Window) -> Result<bool, PlatformError> {
        self.inner().keeps_awake(window)
    }

    fn set_record_titles(&mut self, on: bool) {
        self.inner().set_record_titles(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_desktop() {
        let d = Desktop::detect;
        assert_eq!(d(Some("ubuntu:GNOME"), None), Desktop::Gnome);
        assert_eq!(d(Some("GNOME"), None), Desktop::Gnome);
        assert_eq!(d(Some("GNOME-Classic:GNOME"), None), Desktop::Gnome);
        assert_eq!(d(Some("KDE"), None), Desktop::Kde);
        assert_eq!(d(Some("kde"), None), Desktop::Kde);
        assert_eq!(d(None, Some("true")), Desktop::Kde);
        assert_eq!(d(Some("Hyprland"), None), Desktop::Other);
        assert_eq!(d(None, None), Desktop::Other);
    }
}
