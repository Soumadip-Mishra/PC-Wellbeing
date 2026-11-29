//! Per-OS sources of focus, idle and lock state, and of background activity.
//!
//! Each OS implements [`Platform`]; [`poll`] turns one round of readings into
//! an [`Observed`] snapshot for the sessionizer. [`BackgroundSource`] reports
//! CPU and audio per app for background time. A failing source never stops
//! tracking: it falls back to the safest reading and is reported in
//! [`Health`] or [`BackgroundHealth`] so the UI can show a banner.

#[cfg(target_os = "linux")]
pub mod gnome;
#[cfg(target_os = "linux")]
pub mod kde;
#[cfg(target_os = "linux")]
pub mod kde_session;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod linux_audio;
#[cfg(target_os = "linux")]
pub mod linux_desktop;
#[cfg(target_os = "linux")]
pub mod linux_focus;
#[cfg(target_os = "linux")]
pub mod linux_proc;
#[cfg(target_os = "linux")]
pub mod linux_session;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "macos", test))]
pub mod macos_apps;
#[cfg(target_os = "macos")]
pub mod macos_audio;
#[cfg(target_os = "macos")]
pub mod macos_background;
#[cfg(target_os = "macos")]
pub mod macos_icons;
#[cfg(target_os = "macos")]
pub mod macos_session;
#[cfg(any(windows, test))]
pub mod png;
#[cfg(target_os = "linux")]
pub mod wayland_idle;
#[cfg(windows)]
pub mod windows;
#[cfg(any(windows, test))]
pub mod windows_apps;
#[cfg(windows)]
pub mod windows_audio;
#[cfg(windows)]
pub mod windows_background;
#[cfg(windows)]
pub mod windows_icons;
#[cfg(windows)]
pub mod windows_session;

use std::collections::{BTreeSet, HashSet};
use std::time::Duration;

use crate::background::Activity;
use crate::model::{AppId, Focus};
use crate::sessionizer::Observed;

/// Whether this OS has a tracker yet. Where it has none, the app runs and
/// shows past data but records nothing.
pub const SUPPORTED: bool = cfg!(any(target_os = "linux", target_os = "macos", windows));

/// A platform source failed, for example a D-Bus service is missing.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PlatformError(pub String);

/// The focused window with the details the UI and attribution need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub focus: Focus,
    /// Human-readable app name, such as "Firefox".
    pub name: String,
    /// Process that owns the window, when known.
    pub pid: Option<u32>,
}

impl Window {
    /// Focus is known to exist but not which app has it.
    pub fn unknown() -> Self {
        Self {
            focus: Focus::app(AppId::unknown()),
            name: "Unknown app".to_owned(),
            pid: None,
        }
    }
}

pub trait Platform {
    /// The focused user window, or `None` when no user window has focus.
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError>;
    /// Time since the last keyboard or pointer input.
    fn idle_time(&mut self) -> Result<Duration, PlatformError>;
    /// Whether the screen is locked.
    fn locked(&mut self) -> Result<bool, PlatformError>;
    /// Whether `window`'s app keeps the session active without input, for
    /// example by holding an idle inhibitor while playing a video.
    fn keeps_awake(&mut self, window: &Window) -> Result<bool, PlatformError>;
    /// Tells the platform whether window titles are recorded, so one that
    /// pays for reading them (macOS asks each app) only does so when they
    /// are.
    fn set_record_titles(&mut self, _on: bool) {}
}

/// Which sources failed in the last poll, with their error messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub focus: Option<PlatformError>,
    pub idle: Option<PlatformError>,
    pub lock: Option<PlatformError>,
    pub keep_awake: Option<PlatformError>,
}

impl Health {
    pub fn is_ok(&self) -> bool {
        self == &Self::default()
    }
}

/// One round of readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub observed: Observed,
    pub window: Option<Window>,
    pub health: Health,
}

impl Reading {
    /// Counts the focused app as keeping the session active while it plays
    /// audio, so music or a video with no input still counts as foreground.
    pub fn credit_audio(&mut self, playing: &BTreeSet<AppId>) {
        let obs = &mut self.observed;
        if obs.idle
            && !obs.locked
            && obs
                .focus
                .as_ref()
                .is_some_and(|f| playing.contains(&f.app_id))
        {
            obs.keep_awake = true;
        }
    }

    /// Drops the focused app when the user chose not to track it, so its
    /// time is not recorded at all.
    pub fn exclude(&mut self, excluded: &HashSet<AppId>) {
        if self
            .observed
            .focus
            .as_ref()
            .is_some_and(|f| excluded.contains(&f.app_id))
        {
            self.observed.focus = None;
            self.observed.keep_awake = false;
        }
    }
}

/// Which background sources failed in the last sample.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundHealth {
    pub cpu: Option<PlatformError>,
    pub audio: Option<PlatformError>,
}

impl BackgroundHealth {
    pub fn is_ok(&self) -> bool {
        self == &Self::default()
    }
}

/// One background sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackgroundReading {
    pub activity: Activity,
    pub health: BackgroundHealth,
}

/// Per-app CPU and audio for background time. A failing source reads as no
/// activity, so it can lose background time but never invent it.
pub trait BackgroundSource {
    /// CPU per app since the previous sample and the apps playing audio now.
    fn sample(&mut self) -> BackgroundReading;
    /// Apps playing audio now; cheap enough to ask on every focus poll.
    fn playing(&mut self) -> Result<BTreeSet<AppId>, PlatformError>;
    /// Tells the source which process owns the focused window, so apps that
    /// run outside an app scope of their own can still be attributed.
    fn window_focused(&mut self, window: &Window);
}

/// The stand-in platform for an OS without a tracker. It has no values, so
/// it can never be constructed and [`crate::tracker::start_system`] always
/// fails there.
#[derive(Debug)]
pub enum Unsupported {}

impl Platform for Unsupported {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        match *self {}
    }
    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        match *self {}
    }
    fn locked(&mut self) -> Result<bool, PlatformError> {
        match *self {}
    }
    fn keeps_awake(&mut self, _window: &Window) -> Result<bool, PlatformError> {
        match *self {}
    }
}

impl BackgroundSource for Unsupported {
    fn sample(&mut self) -> BackgroundReading {
        match *self {}
    }
    fn playing(&mut self) -> Result<BTreeSet<AppId>, PlatformError> {
        match *self {}
    }
    fn window_focused(&mut self, _window: &Window) {
        match *self {}
    }
}

/// Reads every source once.
///
/// Fallbacks: an unknown focus counts as "Unknown app" so the daily total
/// still records; a failing idle or lock source reads as active and unlocked;
/// keep-awake is only asked for while the user is idle and reads as `false`
/// on failure, so a broken source can stop time from counting but never
/// inflate it.
pub fn poll(platform: &mut impl Platform, idle_threshold: Duration) -> Reading {
    let mut health = Health::default();

    let locked = platform.locked().unwrap_or_else(|e| {
        health.lock = Some(e);
        false
    });
    let idle = match platform.idle_time() {
        Ok(idle_for) => idle_for >= idle_threshold,
        Err(e) => {
            health.idle = Some(e);
            false
        }
    };
    let window = platform.focused_window().unwrap_or_else(|e| {
        health.focus = Some(e);
        Some(Window::unknown())
    });
    let keep_awake = match &window {
        Some(w) if idle && !locked => platform.keeps_awake(w).unwrap_or_else(|e| {
            health.keep_awake = Some(e);
            false
        }),
        _ => false,
    };

    Reading {
        observed: Observed {
            focus: window.as_ref().map(|w| w.focus.clone()),
            idle,
            locked,
            keep_awake,
        },
        window,
        health,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        window: Option<Result<Option<Window>, PlatformError>>,
        idle: Option<Result<Duration, PlatformError>>,
        locked: Option<Result<bool, PlatformError>>,
        keep_awake: bool,
        keep_awake_calls: usize,
    }

    impl Platform for Fake {
        fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
            self.window.clone().unwrap_or(Ok(None))
        }
        fn idle_time(&mut self) -> Result<Duration, PlatformError> {
            self.idle.clone().unwrap_or(Ok(Duration::ZERO))
        }
        fn locked(&mut self) -> Result<bool, PlatformError> {
            self.locked.clone().unwrap_or(Ok(false))
        }
        fn keeps_awake(&mut self, _window: &Window) -> Result<bool, PlatformError> {
            self.keep_awake_calls += 1;
            Ok(self.keep_awake)
        }
    }

    fn firefox() -> Window {
        Window {
            focus: Focus::app(AppId::new("firefox")),
            name: "Firefox".into(),
            pid: Some(42),
        }
    }

    const THRESHOLD: Duration = Duration::from_secs(300);

    #[test]
    fn healthy_active_reading() {
        let mut p = Fake {
            window: Some(Ok(Some(firefox()))),
            idle: Some(Ok(Duration::from_secs(3))),
            ..Fake::default()
        };
        let r = poll(&mut p, THRESHOLD);
        assert!(r.health.is_ok());
        assert_eq!(r.observed.focus, Some(firefox().focus));
        assert!(!r.observed.idle);
        assert_eq!(
            p.keep_awake_calls, 0,
            "keep-awake is only checked while idle"
        );
    }

    #[test]
    fn keep_awake_checked_only_when_idle_and_unlocked() {
        let mut p = Fake {
            window: Some(Ok(Some(firefox()))),
            idle: Some(Ok(THRESHOLD)),
            keep_awake: true,
            ..Fake::default()
        };
        let r = poll(&mut p, THRESHOLD);
        assert!(r.observed.idle && r.observed.keep_awake);

        p.locked = Some(Ok(true));
        let r = poll(&mut p, THRESHOLD);
        assert!(!r.observed.keep_awake);
        assert_eq!(p.keep_awake_calls, 1);
    }

    #[test]
    fn missing_focus_source_falls_back_to_unknown_app() {
        let mut p = Fake {
            window: Some(Err(PlatformError("extension missing".into()))),
            ..Fake::default()
        };
        let r = poll(&mut p, THRESHOLD);
        assert_eq!(r.observed.focus, Some(Focus::app(AppId::unknown())));
        assert_eq!(
            r.health.focus,
            Some(PlatformError("extension missing".into()))
        );
    }

    #[test]
    fn audio_keeps_only_the_focused_app_awake() {
        let mut p = Fake {
            window: Some(Ok(Some(firefox()))),
            idle: Some(Ok(THRESHOLD)),
            ..Fake::default()
        };
        let mut r = poll(&mut p, THRESHOLD);
        r.credit_audio(&[AppId::new("music")].into());
        assert!(!r.observed.keep_awake);
        r.credit_audio(&[AppId::new("firefox")].into());
        assert!(r.observed.keep_awake);

        p.locked = Some(Ok(true));
        let mut r = poll(&mut p, THRESHOLD);
        r.credit_audio(&[AppId::new("firefox")].into());
        assert!(!r.observed.keep_awake, "a locked screen never counts");
    }

    #[test]
    fn excluded_focus_is_dropped() {
        let mut p = Fake {
            window: Some(Ok(Some(firefox()))),
            ..Fake::default()
        };
        let mut r = poll(&mut p, THRESHOLD);
        r.exclude(&[AppId::new("code")].into());
        assert_eq!(r.observed.focus, Some(firefox().focus));
        r.exclude(&[AppId::new("firefox")].into());
        assert_eq!(r.observed.focus, None);
    }

    #[test]
    fn failing_idle_and_lock_read_as_active() {
        let mut p = Fake {
            window: Some(Ok(Some(firefox()))),
            idle: Some(Err(PlatformError("no idle monitor".into()))),
            locked: Some(Err(PlatformError("no screensaver".into()))),
            ..Fake::default()
        };
        let r = poll(&mut p, THRESHOLD);
        assert!(!r.observed.idle && !r.observed.locked);
        assert!(r.health.idle.is_some() && r.health.lock.is_some());
    }
}
