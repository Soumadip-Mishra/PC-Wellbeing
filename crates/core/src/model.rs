//! Plain data types shared by the tracker, storage and UI layers.

use std::fmt;

use jiff::{SignedDuration, Timestamp};

/// Stable identity of an app: the desktop app ID on Linux, the exe path on
/// Windows, the bundle ID on macOS.
///
/// Every process maps to exactly one `AppId`, so foreground time, background
/// time and data usage all land on the same app row.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppId(String);

impl AppId {
    /// Overview, launcher and other shell UI: shown as the gray System row.
    pub const SYSTEM: &'static str = "system";
    /// Focus is known but the app is not (for example the Shell extension is
    /// missing), so the time still counts toward the daily total.
    pub const UNKNOWN: &'static str = "unknown";

    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn system() -> Self {
        Self::new(Self::SYSTEM)
    }

    pub fn unknown() -> Self {
        Self::new(Self::UNKNOWN)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_system(&self) -> bool {
        self.0 == Self::SYSTEM
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether a span is screen time or activity while the app was not focused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    Foreground,
    Background,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Foreground => "foreground",
            Self::Background => "background",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "foreground" => Some(Self::Foreground),
            "background" => Some(Self::Background),
            _ => None,
        }
    }
}

/// Why a background span counted. Foreground spans have no reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    Audio,
    Cpu,
    Net,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Cpu => "cpu",
            Self::Net => "net",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "audio" => Some(Self::Audio),
            "cpu" => Some(Self::Cpu),
            "net" => Some(Self::Net),
            _ => None,
        }
    }
}

/// The window that currently has focus, as reported by a platform backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub app_id: AppId,
    pub title: Option<String>,
}

impl Focus {
    pub fn app(app_id: AppId) -> Self {
        Self {
            app_id,
            title: None,
        }
    }
}

/// One stored usage interval, `[start, end)` in UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: Timestamp,
    pub end: Timestamp,
    pub app_id: AppId,
    pub kind: EventKind,
    pub reason: Option<Reason>,
    pub title: Option<String>,
}

impl Span {
    pub fn duration(&self) -> SignedDuration {
        self.end.duration_since(self.start)
    }
}

/// Total time for one app over some range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUsage {
    pub app_id: AppId,
    pub duration: SignedDuration,
}

/// Background time for one app, with every reason it counted for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundUsage {
    pub app_id: AppId,
    pub duration: SignedDuration,
    /// Distinct reasons, in [`Reason`] order.
    pub reasons: Vec<Reason>,
}
