//! The tracking loop shared by the desktop app and `pcw-cli track`.
//!
//! [`Tracker::tick`] runs one round: poll the platform, feed both
//! sessionizers, write their ops to storage, and report what changed as
//! [`Event`]s. The caller owns the loop and the clock, calling `tick` about
//! every [`POLL_INTERVAL`] and [`Tracker::finish`] when it stops.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use jiff::Timestamp;

use crate::background::{
    Activity, BackgroundConfig, BackgroundSessionizer, DEFAULT_CPU_THRESHOLD, Rules, active_apps,
};
use crate::model::{AppId, Reason};
use crate::platform::{self, BackgroundHealth, BackgroundSource, Health, Platform};
use crate::sessionizer::{Observed, Sessionizer, SessionizerConfig};
use crate::settings::{self, keys};
use crate::storage::{Storage, StorageError};

/// How often the caller should call [`Tracker::tick`].
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

pub const DEFAULT_IDLE_THRESHOLD: Duration = Duration::from_secs(5 * 60);

/// The user settings that shape tracking.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackerSettings {
    pub idle_threshold: Duration,
    /// Percent of one core above which an unfocused app counts as active.
    pub cpu_threshold: f64,
    pub record_titles: bool,
}

impl Default for TrackerSettings {
    fn default() -> Self {
        Self {
            idle_threshold: DEFAULT_IDLE_THRESHOLD,
            cpu_threshold: DEFAULT_CPU_THRESHOLD,
            record_titles: false,
        }
    }
}

impl TrackerSettings {
    /// Reads the settings from storage, using the defaults for missing keys.
    pub fn load(db: &Storage) -> Result<Self, StorageError> {
        let defaults = Self::default();
        let invalid = |key: &str, value: &str| StorageError::Corrupt(format!("{key} = {value:?}"));

        let idle_threshold = match db.setting(keys::IDLE_THRESHOLD_SECS)? {
            Some(v) => Duration::from_secs(
                v.parse()
                    .map_err(|_| invalid(keys::IDLE_THRESHOLD_SECS, &v))?,
            ),
            None => defaults.idle_threshold,
        };
        let cpu_threshold = match db.setting(keys::BACKGROUND_CPU_PERCENT)? {
            Some(v) => v
                .parse::<f64>()
                .ok()
                .filter(|p| p.is_finite() && *p >= 0.0)
                .ok_or_else(|| invalid(keys::BACKGROUND_CPU_PERCENT, &v))?,
            None => defaults.cpu_threshold,
        };
        let record_titles = match db.setting(keys::RECORD_TITLES)?.as_deref() {
            Some("true") => true,
            Some("false") | None => false,
            Some(v) => return Err(invalid(keys::RECORD_TITLES, v)),
        };
        Ok(Self {
            idle_threshold,
            cpu_threshold,
            record_titles,
        })
    }
}

/// What the user is doing right now, as far as screen time is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The user paused tracking until the given time.
    Paused {
        until: Timestamp,
    },
    Locked,
    /// Idle with nothing keeping the session active.
    Idle,
    NoWindow,
    /// The focused app is on the "Don't track this app" list.
    NotTracked {
        app_id: AppId,
    },
    Focused {
        app_id: AppId,
        name: String,
        /// Only present when title recording is on.
        title: Option<String>,
        /// Idle, but counting because the app plays audio or inhibits idle.
        kept_awake: bool,
    },
}

/// Something that changed during a tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Status(Status),
    /// A focus, idle, lock or keep-awake source failed or recovered.
    Health {
        now: Health,
        before: Health,
    },
    /// The CPU or audio source failed or recovered.
    BackgroundHealth {
        now: BackgroundHealth,
        before: BackgroundHealth,
    },
    /// The set of apps active in the background changed.
    Background(BTreeMap<AppId, Reason>),
    /// A raw background sample, reported only when asked for (see
    /// [`Tracker::new`]); used to calibrate the CPU threshold. Never sent
    /// while the screen is locked.
    Sample {
        at: Timestamp,
        activity: Activity,
        focused: Option<AppId>,
    },
}

pub struct Tracker<P, B> {
    platform: P,
    background: Option<B>,
    settings: TrackerSettings,
    report_samples: bool,
    sessionizer: Sessionizer,
    bg_sessionizer: BackgroundSessionizer,
    excluded: HashSet<AppId>,
    paused_until: Option<Timestamp>,
    /// When to next sample background activity and reload the exclusions
    /// and pause; `None` until the first tick.
    next_sample: Option<Timestamp>,
    last_status: Option<Status>,
    last_health: Health,
    last_bg_health: BackgroundHealth,
    last_background: Option<BTreeMap<AppId, Reason>>,
    last_app: Option<AppId>,
}

impl<P: Platform, B: BackgroundSource> Tracker<P, B> {
    /// A tracker reading `platform`, and `background` when available (with
    /// `None` only foreground time is recorded). `report_samples` adds an
    /// [`Event::Sample`] per background sample.
    pub fn new(
        mut platform: P,
        background: Option<B>,
        settings: TrackerSettings,
        report_samples: bool,
    ) -> Self {
        platform.set_record_titles(settings.record_titles);
        Self {
            platform,
            background,
            sessionizer: Sessionizer::new(SessionizerConfig {
                record_titles: settings.record_titles,
                ..SessionizerConfig::default()
            }),
            bg_sessionizer: BackgroundSessionizer::new(BackgroundConfig::default()),
            settings,
            report_samples,
            excluded: HashSet::new(),
            paused_until: None,
            next_sample: None,
            last_status: None,
            last_health: Health::default(),
            last_bg_health: BackgroundHealth::default(),
            last_background: None,
            last_app: None,
        }
    }

    pub fn settings(&self) -> &TrackerSettings {
        &self.settings
    }

    /// Applies changed settings from the next tick on.
    pub fn set_settings(&mut self, settings: TrackerSettings) {
        self.sessionizer.set_record_titles(settings.record_titles);
        self.platform.set_record_titles(settings.record_titles);
        self.settings = settings;
    }

    /// Reloads the exclusions and the pause at the next tick instead of
    /// within 5 s, after the user changed them.
    pub fn reload_soon(&mut self) {
        self.next_sample = None;
    }

    /// Forgets every open span without writing it, for "Delete all data":
    /// nothing recorded before this call can be written again. The next
    /// tick starts new spans.
    pub fn discard(&mut self) {
        let record_titles = self.settings.record_titles;
        self.sessionizer = Sessionizer::new(SessionizerConfig {
            record_titles,
            ..SessionizerConfig::default()
        });
        self.bg_sessionizer = BackgroundSessionizer::new(*self.bg_sessionizer.config());
        self.last_status = None;
        self.last_background = None;
        self.last_app = None;
    }

    pub fn has_background(&self) -> bool {
        self.background.is_some()
    }

    /// Runs one round at `now` and writes the resulting spans to `db`.
    pub fn tick(&mut self, db: &mut Storage, now: Timestamp) -> Result<Vec<Event>, StorageError> {
        let mut events = Vec::new();
        let sample_due = self.next_sample.is_none_or(|at| now >= at);
        if sample_due {
            self.next_sample = Some(now + self.bg_sessionizer.config().sample_interval);
            // Picks up "Don't track this app" and pause changes made by
            // another process.
            self.excluded = db.excluded_apps()?;
            self.paused_until = settings::paused_until(db, now)?;
        }

        if let Some(until) = self.paused_until.filter(|until| now < *until) {
            let status = Status::Paused { until };
            if self.last_status.as_ref() != Some(&status) {
                events.push(Event::Status(status.clone()));
                self.last_status = Some(status);
            }
            db.apply(&self.sessionizer.observe(now, Observed::default()))?;
            // Ends background spans and forgets the last sample, so the first
            // sample after the pause credits nothing from inside it.
            db.apply(&self.bg_sessionizer.finish())?;
            let none = BTreeMap::new();
            if self.last_background.as_ref() != Some(&none) {
                events.push(Event::Background(none.clone()));
                self.last_background = Some(none);
            }
            return Ok(events);
        }

        let mut reading = platform::poll(&mut self.platform, self.settings.idle_threshold);
        reading.exclude(&self.excluded);
        if let (Some(source), Some(window)) = (&mut self.background, &reading.window) {
            source.window_focused(window);
        }
        if reading.observed.idle
            && let Some(source) = &mut self.background
            && let Ok(playing) = source.playing()
        {
            reading.credit_audio(&playing);
        }

        if reading.health != self.last_health {
            events.push(Event::Health {
                now: reading.health.clone(),
                before: std::mem::replace(&mut self.last_health, reading.health.clone()),
            });
        }

        if let Some(window) = &reading.window
            && self.last_app.as_ref() != Some(&window.focus.app_id)
        {
            if !self.excluded.contains(&window.focus.app_id) {
                db.remember_app_name(&window.focus.app_id, &window.name)?;
            }
            self.last_app = Some(window.focus.app_id.clone());
        }

        let obs = &reading.observed;
        let status = match &reading.window {
            _ if obs.locked => Status::Locked,
            _ if obs.idle && !obs.keep_awake => Status::Idle,
            Some(w) if obs.focus.is_none() => Status::NotTracked {
                app_id: w.focus.app_id.clone(),
            },
            None => Status::NoWindow,
            Some(w) => Status::Focused {
                app_id: w.focus.app_id.clone(),
                name: w.name.clone(),
                title: w
                    .focus
                    .title
                    .clone()
                    .filter(|_| self.settings.record_titles),
                kept_awake: obs.idle,
            },
        };
        if self.last_status.as_ref() != Some(&status) {
            events.push(Event::Status(status.clone()));
            self.last_status = Some(status);
        }

        let locked = reading.observed.locked;
        let focused = reading.window.as_ref().map(|w| w.focus.app_id.clone());
        db.apply(&self.sessionizer.observe(now, reading.observed))?;

        if sample_due && let Some(source) = &mut self.background {
            let sample = source.sample();
            if sample.health != self.last_bg_health {
                events.push(Event::BackgroundHealth {
                    now: sample.health.clone(),
                    before: std::mem::replace(&mut self.last_bg_health, sample.health.clone()),
                });
            }
            let active = active_apps(
                &sample.activity,
                &Rules {
                    cpu_threshold: self.settings.cpu_threshold,
                    foreground: self.sessionizer.current().map(|f| &f.app_id),
                    locked,
                    excluded: &self.excluded,
                },
            );
            db.apply(&self.bg_sessionizer.sample(now, &active))?;
            if self.last_background.as_ref() != Some(&active) {
                events.push(Event::Background(active.clone()));
                self.last_background = Some(active);
            }
            if self.report_samples && !locked {
                events.push(Event::Sample {
                    at: now,
                    activity: sample.activity,
                    focused,
                });
            }
        }
        Ok(events)
    }

    /// Closes every open span at `now`. Call once when tracking stops.
    pub fn finish(&mut self, db: &mut Storage, now: Timestamp) -> Result<(), StorageError> {
        db.apply(&self.sessionizer.finish(now))?;
        db.apply(&self.bg_sessionizer.finish())
    }
}

/// The tracker for this OS: on Linux, focus from the GNOME Shell extension
/// or the KWin script and background activity from cgroups and PipeWire; on
/// Windows, focus from
/// Win32 and background activity from process times and WASAPI; on macOS,
/// focus from NSWorkspace and background activity from process times and
/// Core Audio.
#[cfg(target_os = "linux")]
pub type SystemTracker =
    Tracker<platform::linux_focus::LinuxFocus, platform::linux::LinuxBackground>;
#[cfg(windows)]
pub type SystemTracker =
    Tracker<platform::windows::Windows, platform::windows_background::WindowsBackground>;
#[cfg(target_os = "macos")]
pub type SystemTracker =
    Tracker<platform::macos::Macos, platform::macos_background::MacosBackground>;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub type SystemTracker = Tracker<platform::Unsupported, platform::Unsupported>;

/// Starts this OS's tracker. Fails when the focus sources are unreachable
/// (on Linux, the session bus) or the OS has no tracker yet (see
/// [`platform::SUPPORTED`]). A background source that cannot start is
/// returned as the second value, and the tracker then records foreground
/// time only.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub fn start_system(
    settings: TrackerSettings,
    report_samples: bool,
) -> Result<(SystemTracker, Option<platform::PlatformError>), platform::PlatformError> {
    #[cfg(target_os = "linux")]
    let (focus, background) = (
        platform::linux_focus::LinuxFocus::connect()?,
        platform::linux::LinuxBackground::start(),
    );
    #[cfg(windows)]
    let (focus, background) = (
        platform::windows::Windows::new(),
        platform::windows_background::WindowsBackground::start(),
    );
    #[cfg(target_os = "macos")]
    let (focus, background) = (
        platform::macos::Macos::new(),
        platform::macos_background::MacosBackground::start(),
    );

    let (background, error) = match background {
        Ok(source) => (Some(source), None),
        Err(e) => (None, Some(e)),
    };
    Ok((
        Tracker::new(focus, background, settings, report_samples),
        error,
    ))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn start_system(
    _settings: TrackerSettings,
    _report_samples: bool,
) -> Result<(SystemTracker, Option<platform::PlatformError>), platform::PlatformError> {
    Err(platform::PlatformError(
        "tracking is not available on this OS yet".into(),
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::SignedDuration;

    use super::*;
    use crate::model::{EventKind, Focus};
    use crate::platform::{BackgroundReading, PlatformError, Window};

    #[derive(Default)]
    struct FakePlatform {
        window: Option<Window>,
        idle: Duration,
        locked: bool,
        focus_error: Option<PlatformError>,
    }

    impl Platform for FakePlatform {
        fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
            match &self.focus_error {
                Some(e) => Err(e.clone()),
                None => Ok(self.window.clone()),
            }
        }
        fn idle_time(&mut self) -> Result<Duration, PlatformError> {
            Ok(self.idle)
        }
        fn locked(&mut self) -> Result<bool, PlatformError> {
            Ok(self.locked)
        }
        fn keeps_awake(&mut self, _window: &Window) -> Result<bool, PlatformError> {
            Ok(false)
        }
    }

    #[derive(Default)]
    struct FakeBackground {
        activity: Activity,
        samples: usize,
    }

    impl BackgroundSource for FakeBackground {
        fn sample(&mut self) -> BackgroundReading {
            self.samples += 1;
            BackgroundReading {
                activity: self.activity.clone(),
                health: BackgroundHealth::default(),
            }
        }
        fn playing(&mut self) -> Result<BTreeSet<AppId>, PlatformError> {
            Ok(self.activity.audio.clone())
        }
        fn window_focused(&mut self, _window: &Window) {}
    }

    fn window(app: &str, name: &str) -> Window {
        Window {
            focus: Focus {
                app_id: AppId::new(app),
                title: Some("Secret title".into()),
            },
            name: name.into(),
            pid: Some(7),
        }
    }

    fn t0() -> Timestamp {
        "2026-11-26T10:00:00Z".parse().unwrap()
    }

    /// Ticks once a second for `secs` seconds starting at `from`, returning
    /// every event and the time after the last tick.
    fn run(
        tracker: &mut Tracker<FakePlatform, FakeBackground>,
        db: &mut Storage,
        from: Timestamp,
        secs: i64,
    ) -> (Vec<Event>, Timestamp) {
        let mut events = Vec::new();
        for i in 0..secs {
            events.extend(
                tracker
                    .tick(db, from + SignedDuration::from_secs(i))
                    .unwrap(),
            );
        }
        (events, from + SignedDuration::from_secs(secs))
    }

    #[test]
    fn records_foreground_and_background_time() {
        let mut db = Storage::open_in_memory().unwrap();
        let platform = FakePlatform {
            window: Some(window("code", "VS Code")),
            ..FakePlatform::default()
        };
        let background = FakeBackground {
            activity: Activity {
                cpu: [(AppId::new("terminal"), 50.0), (AppId::new("code"), 80.0)].into(),
                audio: [AppId::new("music")].into(),
            },
            samples: 0,
        };
        let mut tracker = Tracker::new(
            platform,
            Some(background),
            TrackerSettings::default(),
            false,
        );
        let (events, end) = run(&mut tracker, &mut db, t0(), 61);
        tracker.finish(&mut db, end).unwrap();

        assert!(events.contains(&Event::Status(Status::Focused {
            app_id: AppId::new("code"),
            name: "VS Code".into(),
            title: None,
            kept_awake: false,
        })));
        assert!(
            !events.iter().any(|e| matches!(e, Event::Sample { .. })),
            "samples are only reported when asked for"
        );
        assert_eq!(
            db.app_name(&AppId::new("code")).unwrap().as_deref(),
            Some("VS Code")
        );

        let fg = db.foreground_by_app(t0(), end).unwrap();
        assert_eq!(fg.len(), 1);
        assert_eq!(fg[0].app_id, AppId::new("code"));
        assert_eq!(fg[0].duration, SignedDuration::from_secs(61));

        // The focused app's own CPU never counts as background time.
        let bg = db.background_by_app(t0(), end).unwrap();
        let apps: Vec<&str> = bg.iter().map(|u| u.app_id.as_str()).collect();
        assert_eq!(apps, ["music", "terminal"]);
        assert_eq!(bg[0].reasons, [Reason::Audio]);
        assert_eq!(bg[1].reasons, [Reason::Cpu]);
        assert_eq!(tracker.background.as_ref().unwrap().samples, 13);
    }

    #[test]
    fn excluded_apps_are_not_recorded_and_exclusions_reload() {
        let mut db = Storage::open_in_memory().unwrap();
        db.set_excluded(&AppId::new("code"), true).unwrap();
        let platform = FakePlatform {
            window: Some(window("code", "VS Code")),
            ..FakePlatform::default()
        };
        // No background source: exclusions must still reload.
        let mut tracker: Tracker<_, FakeBackground> =
            Tracker::new(platform, None, TrackerSettings::default(), false);
        let (events, mid) = run(&mut tracker, &mut db, t0(), 10);
        assert_eq!(
            events,
            [Event::Status(Status::NotTracked {
                app_id: AppId::new("code")
            })]
        );
        assert_eq!(db.app_name(&AppId::new("code")).unwrap(), None);

        db.set_excluded(&AppId::new("code"), false).unwrap();
        let (_, end) = run(&mut tracker, &mut db, mid, 30);
        tracker.finish(&mut db, end).unwrap();
        let spans = db.spans(t0(), end).unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].kind, EventKind::Foreground);
        // Picked up at the next 5 s reload.
        assert!(spans[0].start >= mid && spans[0].start <= mid + SignedDuration::from_secs(5));
    }

    #[test]
    fn reports_status_health_and_samples() {
        let mut db = Storage::open_in_memory().unwrap();
        let platform = FakePlatform {
            focus_error: Some(PlatformError("extension missing".into())),
            ..FakePlatform::default()
        };
        let settings = TrackerSettings {
            record_titles: true,
            ..TrackerSettings::default()
        };
        let mut tracker = Tracker::new(platform, Some(FakeBackground::default()), settings, true);
        let events = tracker.tick(&mut db, t0()).unwrap();
        assert!(matches!(&events[0], Event::Health { now, .. } if now.focus.is_some()));
        assert!(events.contains(&Event::Status(Status::Focused {
            app_id: AppId::unknown(),
            name: "Unknown app".into(),
            title: None,
            kept_awake: false,
        })));
        assert!(events.contains(&Event::Background(BTreeMap::new())));
        assert!(events.iter().any(|e| matches!(e, Event::Sample { .. })));

        tracker.platform.focus_error = None;
        tracker.platform.window = Some(window("code", "VS Code"));
        let events = tracker
            .tick(&mut db, t0() + SignedDuration::from_secs(1))
            .unwrap();
        assert!(
            matches!(&events[0], Event::Health { now, before } if now.is_ok() && before.focus.is_some())
        );
        assert!(events.contains(&Event::Status(Status::Focused {
            app_id: AppId::new("code"),
            name: "VS Code".into(),
            title: Some("Secret title".into()),
            kept_awake: false,
        })));

        tracker.platform.idle = DEFAULT_IDLE_THRESHOLD;
        let events = tracker
            .tick(&mut db, t0() + SignedDuration::from_secs(2))
            .unwrap();
        assert_eq!(events, [Event::Status(Status::Idle)]);

        tracker.platform.locked = true;
        let events = tracker
            .tick(&mut db, t0() + SignedDuration::from_secs(5))
            .unwrap();
        assert!(events.contains(&Event::Status(Status::Locked)));
        assert!(
            !events.iter().any(|e| matches!(e, Event::Sample { .. })),
            "no samples while locked"
        );
    }

    #[test]
    fn pause_stops_recording_until_it_ends() {
        let mut db = Storage::open_in_memory().unwrap();
        let platform = FakePlatform {
            window: Some(window("code", "VS Code")),
            ..FakePlatform::default()
        };
        let background = FakeBackground {
            activity: Activity {
                audio: [AppId::new("music")].into(),
                ..Activity::default()
            },
            samples: 0,
        };
        let mut tracker = Tracker::new(
            platform,
            Some(background),
            TrackerSettings::default(),
            false,
        );
        let (_, mid) = run(&mut tracker, &mut db, t0(), 60);

        let until = mid + SignedDuration::from_mins(10);
        settings::set_paused_until(&db, Some(until)).unwrap();
        tracker.reload_soon();
        let (events, end_pause) = run(&mut tracker, &mut db, mid, 600);
        assert!(events.contains(&Event::Status(Status::Paused { until })));
        assert!(events.contains(&Event::Background(BTreeMap::new())));
        assert_eq!(end_pause, until);

        let (events, end) = run(&mut tracker, &mut db, until, 60);
        tracker.finish(&mut db, end).unwrap();
        assert!(matches!(events[0], Event::Status(Status::Focused { .. })));

        assert_eq!(
            db.foreground_total(t0(), end).unwrap(),
            SignedDuration::from_secs(120)
        );
        let fg = db.spans(mid + SignedDuration::from_secs(1), until).unwrap();
        assert!(fg.is_empty(), "nothing is recorded while paused: {fg:?}");
    }

    #[test]
    fn titles_can_be_turned_on_and_off_while_tracking() {
        let mut db = Storage::open_in_memory().unwrap();
        let platform = FakePlatform {
            window: Some(window("code", "VS Code")),
            ..FakePlatform::default()
        };
        let mut tracker: Tracker<_, FakeBackground> =
            Tracker::new(platform, None, TrackerSettings::default(), false);
        let (_, a) = run(&mut tracker, &mut db, t0(), 10);
        tracker.set_settings(TrackerSettings {
            record_titles: true,
            ..TrackerSettings::default()
        });
        let (_, b) = run(&mut tracker, &mut db, a, 10);
        tracker.set_settings(TrackerSettings::default());
        let (_, end) = run(&mut tracker, &mut db, b, 10);
        tracker.finish(&mut db, end).unwrap();

        let titles: Vec<Option<String>> = db
            .spans(t0(), end)
            .unwrap()
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert_eq!(titles, [None, Some("Secret title".into()), None]);
    }

    #[test]
    fn discard_forgets_open_spans() {
        let mut db = Storage::open_in_memory().unwrap();
        let platform = FakePlatform {
            window: Some(window("code", "VS Code")),
            ..FakePlatform::default()
        };
        let mut tracker: Tracker<_, FakeBackground> =
            Tracker::new(platform, None, TrackerSettings::default(), false);
        let (_, mid) = run(&mut tracker, &mut db, t0(), 120);
        tracker.discard();
        db.delete_all(false, &[]).unwrap();
        let (events, end) = run(&mut tracker, &mut db, mid, 60);
        tracker.finish(&mut db, end).unwrap();
        assert!(matches!(events[0], Event::Status(Status::Focused { .. })));
        assert_eq!(
            db.foreground_total(Timestamp::MIN, Timestamp::MAX).unwrap(),
            SignedDuration::from_secs(60)
        );
    }

    #[test]
    fn settings_load_defaults_and_reject_bad_values() {
        let db = Storage::open_in_memory().unwrap();
        assert_eq!(
            TrackerSettings::load(&db).unwrap(),
            TrackerSettings::default()
        );

        db.set_setting(keys::IDLE_THRESHOLD_SECS, "120").unwrap();
        db.set_setting(keys::BACKGROUND_CPU_PERCENT, "7.5").unwrap();
        db.set_setting(keys::RECORD_TITLES, "true").unwrap();
        assert_eq!(
            TrackerSettings::load(&db).unwrap(),
            TrackerSettings {
                idle_threshold: Duration::from_secs(120),
                cpu_threshold: 7.5,
                record_titles: true,
            }
        );

        for (key, bad) in [
            (keys::IDLE_THRESHOLD_SECS, "soon"),
            (keys::BACKGROUND_CPU_PERCENT, "-1"),
            (keys::RECORD_TITLES, "yes"),
        ] {
            let db = Storage::open_in_memory().unwrap();
            db.set_setting(key, bad).unwrap();
            assert!(TrackerSettings::load(&db).is_err(), "{key} = {bad}");
        }
    }
}
