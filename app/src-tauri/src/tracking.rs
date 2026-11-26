//! Runs the tracker and the break timer on a background thread for as long
//! as the app runs.
//!
//! Only one tracker may write to the database at a time (see
//! [`pcw_core::lock`]). If `pcw-cli track` already holds the lock, the app
//! waits and takes over as soon as it is released. If tracking fails, for
//! example because the session bus is unreachable, it restarts after a pause.
//!
//! The thread takes [`Command`]s from the app (settings changed, snooze,
//! delete all data) and reports a [`Live`] snapshot through a [`Listener`]
//! whenever what the tray or the window shows changes.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use jiff::SignedDuration;
use pcw_core::breaks::BreakState;
use pcw_core::settings::KEPT_ON_RESET;
use pcw_core::storage::Storage;
use serde::Serialize;

use crate::lock;
use crate::logging::{log_error, log_warn};

/// How often to try again for the lock while another tracker holds it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const LOCK_RETRY: Duration = Duration::from_secs(10);
/// How long to wait before restarting after tracking failed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const RESTART_DELAY: Duration = Duration::from_secs(30);
/// How long Delete all data may take before the UI gives up waiting.
const DELETE_TIMEOUT: Duration = Duration::from_secs(30);

/// What the tracker thread is doing, as shown in the UI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum TrackerStatus {
    Starting,
    Running,
    /// Another process, such as `pcw-cli track`, is recording.
    OtherTracker,
    /// Tracking failed and restarts after a pause.
    Failed {
        message: String,
    },
    /// This OS has no tracker yet.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Unsupported,
}

/// The break timer as the UI shows it, in whole minutes so the snapshot
/// changes at most once a minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum BreakView {
    Off,
    Paused,
    #[serde(rename_all = "camelCase")]
    Counting {
        used_mins: i64,
        next_in_mins: i64,
    },
    #[serde(rename_all = "camelCase")]
    Due {
        used_mins: i64,
        /// For the Snooze button's label.
        snooze_mins: i64,
    },
}

impl BreakView {
    pub fn new(state: BreakState, snooze: SignedDuration) -> Self {
        let floor = |d: SignedDuration| d.as_mins();
        // "Next break in 1 min" until the very end, never "in 0 min".
        let ceil = |d: SignedDuration| (d.as_secs() + 59).div_euclid(60);
        match state {
            BreakState::Off => Self::Off,
            BreakState::Paused => Self::Paused,
            BreakState::Counting { used, next_in } => Self::Counting {
                used_mins: floor(used),
                next_in_mins: ceil(next_in),
            },
            BreakState::Due { used } => Self::Due {
                used_mins: floor(used),
                snooze_mins: snooze.as_mins(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentApp {
    pub app_id: String,
    pub name: String,
    /// Its screen time today, in whole minutes.
    pub today_mins: i64,
}

/// What the tray and the window show about right now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub tracker: TrackerStatus,
    /// UTC milliseconds, while tracking is paused.
    pub paused_until: Option<i64>,
    /// The Shell extension does not answer, so apps show as Unknown app.
    pub focus_missing: bool,
    pub breaks: BreakView,
    pub current: Option<CurrentApp>,
    /// Today's screen time in whole minutes.
    pub today_mins: i64,
    /// The configured time zone, for showing `paused_until`.
    pub time_zone: String,
}

impl Live {
    pub fn new(tracker: TrackerStatus) -> Self {
        Self {
            tracker,
            paused_until: None,
            focus_missing: false,
            breaks: BreakView::Off,
            current: None,
            today_mins: 0,
            time_zone: "UTC".into(),
        }
    }
}

/// Receives what the tracker thread reports. Called on the tracker thread.
pub trait Listener: Send + Sync + 'static {
    fn live_changed(&self, live: &Live);
    /// Time for a break, after `used` of continuous use.
    fn break_due(&self, used: SignedDuration, snooze: SignedDuration);
    /// The user took a break; any reminder still showing is stale.
    fn break_taken(&self);
}

/// Something the app asks the tracker thread to do.
pub enum Command {
    /// Settings changed in the database: apply them now.
    Reload,
    Snooze,
    Skip,
    /// Erases all history, forgetting open spans first, and replies when
    /// done.
    DeleteAll {
        reset_settings: bool,
        done: Sender<Result<(), String>>,
    },
}

enum Message {
    Stop,
    Command(Command),
}

struct Shared {
    live: Mutex<Live>,
    listener: Box<dyn Listener>,
}

impl Shared {
    /// Updates the snapshot and tells the listener if it changed.
    fn update(&self, change: impl FnOnce(&mut Live)) {
        let snapshot = {
            let mut live = lock(&self.live);
            let before = live.clone();
            change(&mut live);
            if *live == before {
                return;
            }
            live.clone()
        };
        self.listener.live_changed(&snapshot);
    }

    fn set_status(&self, status: TrackerStatus) {
        self.update(|live| {
            if status != TrackerStatus::Running {
                live.current = None;
                live.focus_missing = false;
                live.breaks = BreakView::Off;
                live.paused_until = None;
            }
            live.tracker = status;
        });
    }
}

/// Owns the tracker thread. [`TrackerHandle::stop`] closes open spans and
/// waits for the thread to finish.
pub struct TrackerHandle {
    shared: Arc<Shared>,
    sender: Sender<Message>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl TrackerHandle {
    pub fn spawn(db_path: PathBuf, listener: impl Listener) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            live: Mutex::new(Live::new(TrackerStatus::Starting)),
            listener: Box::new(listener),
        });
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::Builder::new().name("tracker".into()).spawn({
            let shared = Arc::clone(&shared);
            move || supervise(&db_path, &shared, &receiver)
        })?;
        Ok(Self {
            shared,
            sender,
            thread: Mutex::new(Some(thread)),
        })
    }

    pub fn live(&self) -> Live {
        lock(&self.shared.live).clone()
    }

    pub fn send(&self, command: Command) {
        let _ = self.sender.send(Message::Command(command));
    }

    /// Erases all history and waits until it is done.
    pub fn delete_all(&self, reset_settings: bool) -> Result<(), String> {
        let (done, result) = mpsc::channel();
        self.send(Command::DeleteAll {
            reset_settings,
            done,
        });
        result
            .recv_timeout(DELETE_TIMEOUT)
            .map_err(|_| "the tracker did not respond".to_owned())?
    }

    /// Stops tracking and waits for open spans to be written. Safe to call
    /// more than once.
    pub fn stop(&self) {
        let Some(thread) = lock(&self.thread).take() else {
            return;
        };
        let _ = self.sender.send(Message::Stop);
        if thread.join().is_err() {
            log_error!("The tracker thread panicked while stopping.");
        }
    }
}

/// What a wait for messages ended with.
enum Wait {
    Timeout,
    Stop,
    Command(Command),
}

fn wait(messages: &Receiver<Message>, timeout: Duration) -> Wait {
    match messages.recv_timeout(timeout) {
        Ok(Message::Command(command)) => Wait::Command(command),
        Err(RecvTimeoutError::Timeout) => Wait::Timeout,
        // A stop request, or the handle is gone.
        Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => Wait::Stop,
    }
}

/// Waits up to `timeout` while not tracking, still answering Delete all
/// data. Returns `true` when asked to stop.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn idle_wait(db_path: &Path, messages: &Receiver<Message>, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match wait(messages, left) {
            Wait::Timeout => return false,
            Wait::Stop => return true,
            Wait::Command(command) => handle_offline(db_path, command),
        }
    }
}

/// Handles a command while no tracker runs in this app. Only Delete all
/// data has work to do: there are no open spans to forget.
fn handle_offline(db_path: &Path, command: Command) {
    if let Command::DeleteAll {
        reset_settings,
        done,
    } = command
    {
        let result = Storage::open(db_path)
            .and_then(|mut db| {
                db.delete_all(reset_settings, KEPT_ON_RESET)?;
                compact(&db);
                Ok(())
            })
            .map_err(|e| describe(&e));
        let _ = done.send(result);
    }
}

fn compact(db: &Storage) {
    if let Err(e) = db.compact() {
        log_warn!(
            "Could not compact the database after deleting: {}",
            describe(&e)
        );
    }
}

/// `error` and its sources, joined like "database error: disk I/O error".
fn describe(error: &dyn Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(e) = source {
        message.push_str(": ");
        message.push_str(&e.to_string());
        source = e.source();
    }
    message
}

#[cfg(target_os = "linux")]
fn supervise(db_path: &Path, shared: &Shared, messages: &Receiver<Message>) {
    loop {
        match linux::run(db_path, shared, messages) {
            Ok(()) => return,
            Err(e) => {
                let message = describe(e.as_ref());
                log_error!("Tracking failed, restarting in {RESTART_DELAY:?}: {message}");
                shared.set_status(TrackerStatus::Failed { message });
                if idle_wait(db_path, messages, RESTART_DELAY) {
                    return;
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::error::Error;
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use jiff::{SignedDuration, Timestamp};
    use pcw_core::breaks::{BreakEvent, BreakTimer, Presence};
    use pcw_core::lock::TrackerLock;
    use pcw_core::model::AppId;
    use pcw_core::settings::{KEPT_ON_RESET, Settings};
    use pcw_core::storage::Storage;
    use pcw_core::tracker::{self, Event, POLL_INTERVAL, Status};

    use super::{
        BreakView, Command, CurrentApp, LOCK_RETRY, Message, Shared, TrackerStatus, Wait, compact,
        describe, idle_wait, wait,
    };
    use crate::logging::{log_info, log_warn};

    /// How often today's totals are recounted; spans are flushed every 30 s.
    const TOTALS_INTERVAL: SignedDuration = SignedDuration::from_secs(30);

    /// Tracks until asked to stop. Returns an error when tracking cannot go
    /// on.
    pub(super) fn run(
        db_path: &Path,
        shared: &Shared,
        messages: &Receiver<Message>,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let _lock = loop {
            if let Some(lock) = TrackerLock::try_acquire(db_path)? {
                break lock;
            }
            shared.set_status(TrackerStatus::OtherTracker);
            if idle_wait(db_path, messages, LOCK_RETRY) {
                return Ok(());
            }
        };

        let mut db = Storage::open(db_path)?;
        let mut settings = Settings::load(&db)?;
        let (mut tracker, background_error) =
            tracker::start_gnome(settings.tracker.clone(), false)?;
        if let Some(e) = background_error {
            log_warn!("Background time unavailable, recording foreground only: {e}");
        }
        let mut breaks = BreakTimer::new(settings.breaks);
        let mut state = LoopState::new();
        shared.set_status(TrackerStatus::Running);
        log_info!("Tracking started.");

        let result = loop {
            let now = Timestamp::now();
            let events = match tracker.tick(&mut db, now) {
                Ok(events) => events,
                Err(e) => break Err(e),
            };
            for event in events {
                state.apply(event, now, settings.tracker.idle_threshold);
            }
            match breaks.observe(now, state.presence) {
                Some(BreakEvent::Due { used }) => {
                    shared.listener.break_due(used, settings.breaks.snooze)
                }
                Some(BreakEvent::Taken) => shared.listener.break_taken(),
                None => {}
            }
            if state.totals_due(now)
                && let Err(e) = state.count_totals(&mut db, now)
            {
                log_warn!("Could not count today's totals: {}", describe(&e));
            }
            shared.update(|live| state.fill(live, &breaks));

            match wait(messages, POLL_INTERVAL) {
                Wait::Timeout => {}
                Wait::Stop => break Ok(()),
                Wait::Command(Command::Reload) => match Settings::load(&db) {
                    Ok(loaded) => {
                        tracker.set_settings(loaded.tracker.clone());
                        tracker.reload_soon();
                        breaks.set_config(loaded.breaks);
                        settings = loaded;
                        state.next_totals = None;
                    }
                    Err(e) => log_warn!("Could not reload the settings: {}", describe(&e)),
                },
                Wait::Command(Command::Snooze) => breaks.snooze(),
                Wait::Command(Command::Skip) => breaks.skip(),
                Wait::Command(Command::DeleteAll {
                    reset_settings,
                    done,
                }) => {
                    tracker.discard();
                    let result = db.delete_all(reset_settings, KEPT_ON_RESET);
                    if result.is_ok() {
                        compact(&db);
                        log_info!("All data deleted (settings reset: {reset_settings}).");
                        if let Ok(loaded) = Settings::load(&db) {
                            tracker.set_settings(loaded.tracker.clone());
                            breaks.set_config(loaded.breaks);
                            settings = loaded;
                        }
                        tracker.reload_soon();
                        state.next_totals = None;
                    }
                    let _ = done.send(result.map_err(|e| describe(&e)));
                }
            }
        };
        // Close open spans either way, so a failure loses no recorded time.
        let finished = tracker.finish(&mut db, Timestamp::now());
        log_info!("Tracking stopped.");
        result?;
        finished?;
        Ok(())
    }

    /// What the loop knows between ticks.
    struct LoopState {
        status: Option<Status>,
        presence: Presence,
        focus_missing: bool,
        /// When today's totals are next recounted; `None` for right away.
        next_totals: Option<Timestamp>,
        today_mins: i64,
        app_mins: HashMap<AppId, i64>,
        time_zone: String,
    }

    impl LoopState {
        fn new() -> Self {
            Self {
                status: None,
                presence: Presence::Present,
                focus_missing: false,
                next_totals: None,
                today_mins: 0,
                app_mins: HashMap::new(),
                time_zone: "UTC".into(),
            }
        }

        fn apply(&mut self, event: Event, now: Timestamp, idle_threshold: std::time::Duration) {
            match event {
                Event::Status(status) => {
                    self.presence = match &status {
                        Status::Paused { .. } => Presence::Paused,
                        Status::Locked => Presence::Away { since: now },
                        // Idle is reported once the threshold has passed
                        // since the last input.
                        Status::Idle => Presence::Away {
                            since: now
                                - SignedDuration::try_from(idle_threshold)
                                    .unwrap_or(SignedDuration::ZERO),
                        },
                        _ => Presence::Present,
                    };
                    // Show the new app's time today right away.
                    if current_app(self.status.as_ref()) != current_app(Some(&status)) {
                        self.next_totals = None;
                    }
                    self.status = Some(status);
                }
                Event::Health {
                    now: health,
                    before,
                } => {
                    self.focus_missing = health.focus.is_some();
                    if health.is_ok() {
                        log_info!("All tracking sources work again.");
                    } else if health != before {
                        log_warn!("Some tracking sources are unavailable: {health:?}");
                    }
                }
                Event::BackgroundHealth { now: health, .. } => {
                    if !health.is_ok() {
                        log_warn!("Some background sources are unavailable: {health:?}");
                    }
                }
                Event::Background(_) | Event::Sample { .. } => {}
            }
        }

        fn totals_due(&self, now: Timestamp) -> bool {
            self.next_totals.is_none_or(|at| now >= at)
        }

        fn count_totals(
            &mut self,
            db: &mut Storage,
            now: Timestamp,
        ) -> Result<(), pcw_core::storage::StorageError> {
            self.next_totals = Some(now + TOTALS_INTERVAL);
            let (calendar, _) = db.calendar_or_default()?;
            let day = calendar.day_range(calendar.day_of(now));
            self.time_zone = calendar.config_at(now).time_zone().to_owned();
            let usage = db.foreground_by_app(day.start, day.end)?;
            self.today_mins = usage
                .iter()
                .map(|u| u.duration)
                .sum::<SignedDuration>()
                .as_mins();
            self.app_mins = usage
                .into_iter()
                .map(|u| (u.app_id, u.duration.as_mins()))
                .collect();
            Ok(())
        }

        fn fill(&self, live: &mut super::Live, breaks: &BreakTimer) {
            live.tracker = TrackerStatus::Running;
            live.focus_missing = self.focus_missing;
            live.breaks = BreakView::new(breaks.state(), breaks.config().snooze);
            live.paused_until = match &self.status {
                Some(Status::Paused { until }) => Some(until.as_millisecond()),
                _ => None,
            };
            live.current = match &self.status {
                Some(Status::Focused { app_id, name, .. }) => Some(CurrentApp {
                    app_id: app_id.to_string(),
                    name: name.clone(),
                    today_mins: self.app_mins.get(app_id).copied().unwrap_or(0),
                }),
                _ => None,
            };
            live.today_mins = self.today_mins;
            live.time_zone.clone_from(&self.time_zone);
        }
    }

    fn current_app(status: Option<&Status>) -> Option<&AppId> {
        match status {
            Some(Status::Focused { app_id, .. }) => Some(app_id),
            _ => None,
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn supervise(db_path: &Path, shared: &Shared, messages: &Receiver<Message>) {
    shared.set_status(TrackerStatus::Unsupported);
    crate::logging::log_info!("Tracking is not available on this OS yet.");
    while !idle_wait(db_path, messages, Duration::from_secs(3600)) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_error_chains() {
        let inner = std::io::Error::other("disk full");
        let outer = pcw_core::storage::StorageError::Io(inner);
        assert_eq!(
            describe(&outer),
            "could not prepare the database file: disk full"
        );
    }

    #[test]
    fn break_view_rounds_to_whole_minutes() {
        let mins = SignedDuration::from_mins;
        let secs = SignedDuration::from_secs;
        let snooze = mins(10);
        assert_eq!(
            BreakView::new(
                BreakState::Counting {
                    used: mins(59) + secs(59),
                    next_in: secs(1),
                },
                snooze
            ),
            BreakView::Counting {
                used_mins: 59,
                next_in_mins: 1
            }
        );
        assert_eq!(
            BreakView::new(
                BreakState::Counting {
                    used: SignedDuration::ZERO,
                    next_in: mins(60),
                },
                snooze
            ),
            BreakView::Counting {
                used_mins: 0,
                next_in_mins: 60
            }
        );
        assert_eq!(
            BreakView::new(BreakState::Due { used: mins(61) }, snooze),
            BreakView::Due {
                used_mins: 61,
                snooze_mins: 10
            }
        );
    }
}
