//! Runs the tracker on a background thread for as long as the app runs.
//!
//! Only one tracker may write to the database at a time (see
//! [`pcw_core::lock`]). If `pcw-cli track` already holds the lock, the app
//! waits and takes over as soon as it is released. If tracking fails, for
//! example because the session bus is unreachable, it restarts after a pause.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;

use crate::lock;

/// How often to try again for the lock while another tracker holds it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const LOCK_RETRY: Duration = Duration::from_secs(10);
/// How long to wait before restarting after tracking failed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const RESTART_DELAY: Duration = Duration::from_secs(30);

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

type SharedStatus = Arc<Mutex<TrackerStatus>>;

/// Owns the tracker thread. [`TrackerHandle::stop`] closes open spans and
/// waits for the thread to finish.
pub struct TrackerHandle {
    status: SharedStatus,
    running: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
}

impl TrackerHandle {
    pub fn spawn(db_path: PathBuf) -> std::io::Result<Self> {
        let status = Arc::new(Mutex::new(TrackerStatus::Starting));
        let (stop_tx, stop_rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("tracker".into()).spawn({
            let status = Arc::clone(&status);
            move || supervise(&db_path, &status, &stop_rx)
        })?;
        Ok(Self {
            status,
            running: Mutex::new(Some((stop_tx, thread))),
        })
    }

    pub fn status(&self) -> TrackerStatus {
        lock(&self.status).clone()
    }

    /// Stops tracking and waits for open spans to be written. Safe to call
    /// more than once.
    pub fn stop(&self) {
        let Some((stop_tx, thread)) = lock(&self.running).take() else {
            return;
        };
        let _ = stop_tx.send(());
        if thread.join().is_err() {
            eprintln!("The tracker thread panicked while stopping.");
        }
    }
}

fn set(status: &SharedStatus, value: TrackerStatus) {
    *lock(status) = value;
}

/// Waits up to `timeout` for a stop request. Returns `true` when asked to
/// stop (or when the handle is gone).
fn should_stop(stop: &Receiver<()>, timeout: Duration) -> bool {
    !matches!(stop.recv_timeout(timeout), Err(RecvTimeoutError::Timeout))
}

/// `error` and its sources, joined like "database error: disk I/O error".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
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
fn supervise(db_path: &Path, status: &SharedStatus, stop: &Receiver<()>) {
    loop {
        match run(db_path, status, stop) {
            Ok(()) => return,
            Err(e) => {
                let message = describe(e.as_ref());
                eprintln!("Tracking failed, restarting in {RESTART_DELAY:?}: {message}");
                set(status, TrackerStatus::Failed { message });
                if should_stop(stop, RESTART_DELAY) {
                    return;
                }
            }
        }
    }
}

/// Tracks until asked to stop. Returns an error when tracking cannot go on.
#[cfg(target_os = "linux")]
fn run(
    db_path: &Path,
    status: &SharedStatus,
    stop: &Receiver<()>,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    use jiff::Timestamp;
    use pcw_core::lock::TrackerLock;
    use pcw_core::storage::Storage;
    use pcw_core::tracker::{self, Event, POLL_INTERVAL, TrackerSettings};

    let _lock = loop {
        if let Some(lock) = TrackerLock::try_acquire(db_path)? {
            break lock;
        }
        set(status, TrackerStatus::OtherTracker);
        if should_stop(stop, LOCK_RETRY) {
            return Ok(());
        }
    };

    let mut db = Storage::open(db_path)?;
    let settings = TrackerSettings::load(&db)?;
    let (mut tracker, background_error) = tracker::start_gnome(settings, false)?;
    if let Some(e) = background_error {
        eprintln!("Background time unavailable, recording foreground only: {e}");
    }
    set(status, TrackerStatus::Running);

    let result = loop {
        match tracker.tick(&mut db, Timestamp::now()) {
            Ok(events) => {
                for event in events {
                    if let Event::Health { now, .. } = &event
                        && !now.is_ok()
                    {
                        eprintln!("Some tracking sources are unavailable: {now:?}");
                    }
                }
            }
            Err(e) => break Err(e),
        }
        if should_stop(stop, POLL_INTERVAL) {
            break Ok(());
        }
    };
    // Close open spans either way, so a failure loses no recorded time.
    let finished = tracker.finish(&mut db, Timestamp::now());
    result?;
    finished?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn supervise(_db_path: &Path, status: &SharedStatus, _stop: &Receiver<()>) {
    set(status, TrackerStatus::Unsupported);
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
}
