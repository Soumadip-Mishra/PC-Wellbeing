//! User settings stored in the `settings` table, with their defaults and the
//! ranges the app accepts.
//!
//! Missing keys mean the default. Values are checked on save, so a value
//! that fails to load means the database was edited by hand or is damaged.

use jiff::{SignedDuration, Timestamp};

use crate::breaks::BreakConfig;
use crate::storage::{Storage, StorageError};
use crate::tracker::TrackerSettings;

/// Keys in the `settings` table.
pub mod keys {
    pub const IDLE_THRESHOLD_SECS: &str = "idle_threshold_secs";
    /// Background CPU threshold in percent of one core.
    pub const BACKGROUND_CPU_PERCENT: &str = "background_cpu_percent";
    /// `"true"` to record window titles; off when missing.
    pub const RECORD_TITLES: &str = "record_titles";
    pub const BREAKS_ENABLED: &str = "breaks_enabled";
    pub const BREAK_INTERVAL_MINS: &str = "break_interval_mins";
    pub const BREAK_SNOOZE_MINS: &str = "break_snooze_mins";
    /// `system`, `light` or `dark`.
    pub const THEME: &str = "theme";
    pub const RETENTION_DAYS: &str = "retention_days";
    /// While set and in the future, nothing is recorded. UTC milliseconds.
    pub const PAUSED_UNTIL_MS: &str = "paused_until_ms";
    /// `"true"` once the first-run setup is finished.
    pub const ONBOARDED: &str = "onboarded";
}

/// Accepted ranges, inclusive.
pub const IDLE_MINS: (u64, u64) = (1, 60);
pub const CPU_PERCENT: (f64, f64) = (0.5, 100.0);
pub const BREAK_INTERVAL_MINS: (i64, i64) = (1, 240);
pub const BREAK_SNOOZE_MINS: (i64, i64) = (1, 60);
pub const RETENTION_DAYS: (u32, u32) = (7, 3650);
pub const DEFAULT_RETENTION_DAYS: u32 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Everything on the Settings screen that lives in the database. Start at
/// login lives in the OS and the calendar in its own table.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub tracker: TrackerSettings,
    pub breaks: BreakConfig,
    pub theme: Theme,
    /// Spans that ended longer ago than this are deleted.
    pub retention_days: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tracker: TrackerSettings::default(),
            breaks: BreakConfig::default(),
            theme: Theme::default(),
            retention_days: DEFAULT_RETENTION_DAYS,
        }
    }
}

/// A value outside its accepted range.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidSetting(pub String);

fn invalid(key: &str, value: &str) -> StorageError {
    StorageError::Corrupt(format!("{key} = {value:?}"))
}

fn parse_bool(db: &Storage, key: &str, default: bool) -> Result<bool, StorageError> {
    match db.setting(key)?.as_deref() {
        None => Ok(default),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(v) => Err(invalid(key, v)),
    }
}

fn parse_in<T>(db: &Storage, key: &str, (min, max): (T, T), default: T) -> Result<T, StorageError>
where
    T: std::str::FromStr + PartialOrd,
{
    match db.setting(key)? {
        None => Ok(default),
        Some(v) => v
            .parse::<T>()
            .ok()
            .filter(|n| *n >= min && *n <= max)
            .ok_or_else(|| invalid(key, &v)),
    }
}

impl Settings {
    pub fn load(db: &Storage) -> Result<Self, StorageError> {
        let defaults = Self::default();
        let theme = match db.setting(keys::THEME)? {
            None => defaults.theme,
            Some(v) => Theme::parse(&v).ok_or_else(|| invalid(keys::THEME, &v))?,
        };
        let interval = parse_in(
            db,
            keys::BREAK_INTERVAL_MINS,
            BREAK_INTERVAL_MINS,
            defaults.breaks.interval.as_mins(),
        )?;
        let snooze = parse_in(
            db,
            keys::BREAK_SNOOZE_MINS,
            BREAK_SNOOZE_MINS,
            defaults.breaks.snooze.as_mins(),
        )?;
        Ok(Self {
            tracker: TrackerSettings::load(db)?,
            breaks: BreakConfig {
                enabled: parse_bool(db, keys::BREAKS_ENABLED, defaults.breaks.enabled)?,
                interval: SignedDuration::from_mins(interval),
                snooze: SignedDuration::from_mins(snooze),
            },
            theme,
            retention_days: parse_in(
                db,
                keys::RETENTION_DAYS,
                RETENTION_DAYS,
                defaults.retention_days,
            )?,
        })
    }

    /// Checks every value against its accepted range.
    pub fn validate(&self) -> Result<(), InvalidSetting> {
        let idle = self.tracker.idle_threshold;
        if idle.subsec_nanos() != 0
            || !idle.as_secs().is_multiple_of(60)
            || !(IDLE_MINS.0..=IDLE_MINS.1).contains(&(idle.as_secs() / 60))
        {
            return Err(InvalidSetting(format!(
                "idle time must be {} to {} whole minutes",
                IDLE_MINS.0, IDLE_MINS.1
            )));
        }
        let cpu = self.tracker.cpu_threshold;
        if !(cpu.is_finite() && cpu >= CPU_PERCENT.0 && cpu <= CPU_PERCENT.1) {
            return Err(InvalidSetting(format!(
                "the background CPU threshold must be {}% to {}%",
                CPU_PERCENT.0, CPU_PERCENT.1
            )));
        }
        for (what, value, (min, max)) in [
            ("break interval", self.breaks.interval, BREAK_INTERVAL_MINS),
            ("snooze time", self.breaks.snooze, BREAK_SNOOZE_MINS),
        ] {
            if value.subsec_nanos() != 0
                || value.as_secs() % 60 != 0
                || !(min..=max).contains(&value.as_mins())
            {
                return Err(InvalidSetting(format!(
                    "the {what} must be {min} to {max} whole minutes"
                )));
            }
        }
        if !(RETENTION_DAYS.0..=RETENTION_DAYS.1).contains(&self.retention_days) {
            return Err(InvalidSetting(format!(
                "history must be kept {} to {} days",
                RETENTION_DAYS.0, RETENTION_DAYS.1
            )));
        }
        Ok(())
    }

    /// Validates and stores every value in one transaction.
    pub fn save(&self, db: &mut Storage) -> Result<(), SaveError> {
        self.validate()?;
        let bool_str = |b: bool| if b { "true" } else { "false" }.to_owned();
        db.set_settings(&[
            (
                keys::IDLE_THRESHOLD_SECS,
                self.tracker.idle_threshold.as_secs().to_string(),
            ),
            (
                keys::BACKGROUND_CPU_PERCENT,
                self.tracker.cpu_threshold.to_string(),
            ),
            (keys::RECORD_TITLES, bool_str(self.tracker.record_titles)),
            (keys::BREAKS_ENABLED, bool_str(self.breaks.enabled)),
            (
                keys::BREAK_INTERVAL_MINS,
                self.breaks.interval.as_mins().to_string(),
            ),
            (
                keys::BREAK_SNOOZE_MINS,
                self.breaks.snooze.as_mins().to_string(),
            ),
            (keys::THEME, self.theme.as_str().to_owned()),
            (keys::RETENTION_DAYS, self.retention_days.to_string()),
        ])?;
        Ok(())
    }

    /// How far back history is kept at `now`.
    pub fn retention_cutoff(&self, now: Timestamp) -> Timestamp {
        now - SignedDuration::from_hours(24 * i64::from(self.retention_days))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Invalid(#[from] InvalidSetting),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// When tracking resumes, if it is paused at `now`.
pub fn paused_until(db: &Storage, now: Timestamp) -> Result<Option<Timestamp>, StorageError> {
    let Some(v) = db.setting(keys::PAUSED_UNTIL_MS)? else {
        return Ok(None);
    };
    let until = v
        .parse::<i64>()
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .ok_or_else(|| invalid(keys::PAUSED_UNTIL_MS, &v))?;
    Ok((until > now).then_some(until))
}

/// Pauses tracking until `until`, or resumes it with `None`.
pub fn set_paused_until(db: &Storage, until: Option<Timestamp>) -> Result<(), StorageError> {
    match until {
        Some(t) => db.set_setting(keys::PAUSED_UNTIL_MS, &t.as_millisecond().to_string()),
        None => db.delete_setting(keys::PAUSED_UNTIL_MS),
    }
}

/// Whether the first-run setup is finished.
pub fn onboarded(db: &Storage) -> Result<bool, StorageError> {
    parse_bool(db, keys::ONBOARDED, false)
}

pub fn set_onboarded(db: &Storage) -> Result<(), StorageError> {
    db.set_setting(keys::ONBOARDED, "true")
}

/// Settings kept by "Delete all data" even with "Also reset settings": the
/// first-run setup stays finished.
pub const KEPT_ON_RESET: &[&str] = &[keys::ONBOARDED];

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn defaults_round_trip_and_custom_values_load() {
        let mut db = Storage::open_in_memory().unwrap();
        assert_eq!(Settings::load(&db).unwrap(), Settings::default());

        let custom = Settings {
            tracker: TrackerSettings {
                idle_threshold: Duration::from_secs(120),
                cpu_threshold: 7.5,
                record_titles: true,
            },
            breaks: BreakConfig {
                enabled: false,
                interval: SignedDuration::from_mins(2),
                snooze: SignedDuration::from_mins(1),
            },
            theme: Theme::Dark,
            retention_days: 30,
        };
        custom.save(&mut db).unwrap();
        assert_eq!(Settings::load(&db).unwrap(), custom);
    }

    #[test]
    fn rejects_out_of_range_values() {
        let mut db = Storage::open_in_memory().unwrap();
        let cases: [fn(&mut Settings); 6] = [
            |s| s.tracker.idle_threshold = Duration::from_secs(30),
            |s| s.tracker.idle_threshold = Duration::from_secs(90),
            |s| s.tracker.cpu_threshold = f64::NAN,
            |s| s.breaks.interval = SignedDuration::ZERO,
            |s| s.breaks.snooze = SignedDuration::from_mins(61),
            |s| s.retention_days = 1,
        ];
        for change in cases {
            let mut settings = Settings::default();
            change(&mut settings);
            assert!(matches!(settings.save(&mut db), Err(SaveError::Invalid(_))));
        }
        assert_eq!(Settings::load(&db).unwrap(), Settings::default());

        db.set_setting(keys::THEME, "blue").unwrap();
        assert!(Settings::load(&db).is_err());
    }

    #[test]
    fn pause_expires_and_onboarding_is_remembered() {
        let db = Storage::open_in_memory().unwrap();
        let now: Timestamp = "2026-11-26T10:00:00Z".parse().unwrap();
        assert_eq!(paused_until(&db, now).unwrap(), None);
        let until = now + SignedDuration::from_hours(1);
        set_paused_until(&db, Some(until)).unwrap();
        assert_eq!(paused_until(&db, now).unwrap(), Some(until));
        assert_eq!(paused_until(&db, until).unwrap(), None);
        set_paused_until(&db, None).unwrap();
        assert_eq!(paused_until(&db, now).unwrap(), None);

        assert!(!onboarded(&db).unwrap());
        set_onboarded(&db).unwrap();
        assert!(onboarded(&db).unwrap());
    }
}
