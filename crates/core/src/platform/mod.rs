//! Per-OS sources of focus, idle and lock state.
//!
//! Each OS implements [`Platform`]; [`poll`] turns one round of readings into
//! an [`Observed`] snapshot for the sessionizer. A failing source never stops
//! tracking: it falls back to the safest reading and is reported in
//! [`Health`] so the UI can show a banner.

#[cfg(target_os = "linux")]
pub mod gnome;

use std::time::Duration;

use crate::model::{AppId, Focus};
use crate::sessionizer::Observed;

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
