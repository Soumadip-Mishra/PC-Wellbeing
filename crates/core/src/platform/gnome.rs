//! GNOME on Wayland: focus from the bundled Shell extension, idle time from
//! Mutter, lock state from the GNOME screensaver, and idle inhibitors from
//! the session manager, all over the session D-Bus.
//!
//! Wayland gives normal apps no way to see the focused window, which is why
//! the Shell extension (`gnome-extension/pc-wellbeing@local`) exists. Every
//! call here is a short blocking D-Bus call, so the backend can be polled from
//! a plain thread.

use std::time::Duration;

use zbus::{Connection, OwnedObjectPath, wire::DynamicDeserialize};

use super::{Platform, PlatformError, Window};
use crate::model::{AppId, Focus};

/// UUID of the bundled Shell extension.
pub const EXTENSION_UUID: &str = "pc-wellbeing@local";

const EXT_BUS: &str = "io.github.soumadip_mishra.PCWellbeing.Shell";
const EXT_PATH: &str = "/io/github/soumadip_mishra/PCWellbeing/Shell";
const EXT_IFACE: &str = "io.github.soumadip_mishra.PCWellbeing.Shell1";

const IDLE_BUS: &str = "org.gnome.Mutter.IdleMonitor";
const IDLE_PATH: &str = "/org/gnome/Mutter/IdleMonitor/Core";

const SCREENSAVER: &str = "org.gnome.ScreenSaver";
const SCREENSAVER_PATH: &str = "/org/gnome/ScreenSaver";

const SESSION_BUS: &str = "org.gnome.SessionManager";
const SESSION_PATH: &str = "/org/gnome/SessionManager";
const INHIBITOR_IFACE: &str = "org.gnome.SessionManager.Inhibitor";
/// `GsmInhibitorFlag` value for "inhibit the session being marked as idle".
const INHIBIT_IDLE: u32 = 8;

impl From<zbus::Error> for PlatformError {
    fn from(e: zbus::Error) -> Self {
        Self(e.to_string())
    }
}

pub struct Gnome {
    conn: Connection,
}

impl Gnome {
    /// Connects to the session bus.
    pub fn connect() -> Result<Self, PlatformError> {
        Ok(Self {
            conn: zbus::block_on(Connection::session())?,
        })
    }

    fn call<R>(&self, dest: &str, path: &str, iface: &str, method: &str) -> Result<R, PlatformError>
    where
        R: for<'d> DynamicDeserialize<'d>,
    {
        zbus::block_on(async {
            let reply = self
                .conn
                .call_method(Some(dest), path, Some(iface), method, &())
                .await?;
            reply.body().deserialize::<R>()
        })
        .map_err(|e| PlatformError(format!("{dest}.{method}: {e}")))
    }

    /// App IDs of everything currently inhibiting idle.
    fn idle_inhibitors(&self) -> Result<Vec<String>, PlatformError> {
        let paths: Vec<OwnedObjectPath> =
            self.call(SESSION_BUS, SESSION_PATH, SESSION_BUS, "GetInhibitors")?;
        let mut apps = Vec::new();
        for path in paths {
            // Inhibitors come and go between calls; skip ones that vanished.
            let Ok(flags) =
                self.call::<u32>(SESSION_BUS, path.as_str(), INHIBITOR_IFACE, "GetFlags")
            else {
                continue;
            };
            if flags & INHIBIT_IDLE == 0 {
                continue;
            }
            if let Ok(app) =
                self.call::<String>(SESSION_BUS, path.as_str(), INHIBITOR_IFACE, "GetAppId")
            {
                apps.push(app);
            }
        }
        Ok(apps)
    }
}

impl Platform for Gnome {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        let (app_id, name, pid, title): (String, String, u32, String) =
            self.call(EXT_BUS, EXT_PATH, EXT_IFACE, "GetFocus")?;
        if app_id.is_empty() {
            return Ok(None);
        }
        Ok(Some(Window {
            focus: Focus {
                app_id: AppId::new(app_id),
                title: (!title.is_empty()).then_some(title),
            },
            name,
            pid: (pid != 0).then_some(pid),
        }))
    }

    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        let ms: u64 = self.call(IDLE_BUS, IDLE_PATH, IDLE_BUS, "GetIdletime")?;
        Ok(Duration::from_millis(ms))
    }

    fn locked(&mut self) -> Result<bool, PlatformError> {
        self.call(SCREENSAVER, SCREENSAVER_PATH, SCREENSAVER, "GetActive")
    }

    fn keeps_awake(&mut self, window: &Window) -> Result<bool, PlatformError> {
        let app_id = window.focus.app_id.as_str();
        Ok(self
            .idle_inhibitors()?
            .iter()
            .any(|inhibitor| inhibitor_matches(app_id, inhibitor)))
    }
}

/// Whether an idle inhibitor registered as `inhibitor_app` belongs to the
/// focused app `app_id`.
///
/// Session-manager app IDs are loose: a desktop ID, a bare name or an exe
/// path such as `/usr/bin/google-chrome-stable` for app `google-chrome`.
/// Mutter registers Wayland idle-inhibit requests as app `mutter`; the
/// protocol only inhibits while the requesting surface is visible, so it is
/// credited to the focused app.
pub fn inhibitor_matches(app_id: &str, inhibitor_app: &str) -> bool {
    let inhibitor = normalize(inhibitor_app);
    if inhibitor == "mutter" {
        return true;
    }
    let app = normalize(app_id);
    let last_segment = app.rsplit('.').next().unwrap_or_default();
    let snap_name = app.split('_').next().unwrap_or_default();
    [app.as_str(), last_segment, snap_name]
        .into_iter()
        .filter(|candidate| candidate.len() >= 2)
        .any(|candidate| {
            candidate == inhibitor
                || inhibitor.starts_with(&format!("{candidate}-"))
                || candidate.starts_with(&format!("{inhibitor}-"))
        })
}

fn normalize(id: &str) -> String {
    let base = id.rsplit('/').next().unwrap_or(id);
    base.strip_suffix(".desktop").unwrap_or(base).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_loose_inhibitor_ids() {
        assert!(inhibitor_matches(
            "google-chrome",
            "/usr/bin/google-chrome-stable"
        ));
        assert!(inhibitor_matches("org.mozilla.firefox", "firefox"));
        assert!(inhibitor_matches("firefox_firefox", "firefox"));
        assert!(inhibitor_matches(
            "org.gnome.Totem",
            "org.gnome.Totem.desktop"
        ));
        assert!(inhibitor_matches("anything", "mutter"));
    }

    #[test]
    fn rejects_other_apps() {
        assert!(!inhibitor_matches("code", "/usr/bin/google-chrome-stable"));
        assert!(!inhibitor_matches("org.gnome.Nautilus", "org.gnome.Totem"));
        assert!(!inhibitor_matches("vlc", "vlc2"));
        assert!(!inhibitor_matches("", "firefox"));
    }
}
