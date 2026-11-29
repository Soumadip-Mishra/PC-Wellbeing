//! Idle time on Wayland compositors that have no D-Bus call for it, such as
//! KWin, through the `ext-idle-notify-v1` protocol.
//!
//! The protocol only says when the seat went idle after a timeout and when
//! input resumed, so the monitor asks to hear after [`NOTIFY_AFTER`] and adds
//! that to the time since. It keeps two notifications where the compositor
//! offers version 2 (KWin from Plasma 6.4):
//!
//! - an input one, which goes idle whenever there is no input, and gives the
//!   idle time;
//! - a plain one, which also stays awake while a visible window holds a
//!   Wayland idle inhibitor (a video player, for example).
//!
//! Input idle while the plain one is awake means an inhibitor keeps the
//! session active. Older compositors only have the plain one, which then
//! gives the idle time and simply never goes idle while inhibited.
//!
//! Events are read on a thread of the monitor's own. Dropping the monitor
//! asks that thread to stop and wakes it with a round trip to the
//! compositor, so the connection closes without an error.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_callback::WlCallback, wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

use super::PlatformError;

/// How long without input before the compositor reports the seat idle.
pub const NOTIFY_AFTER: Duration = Duration::from_secs(1);

/// What the monitor knows right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleReading {
    /// Time since the last keyboard or pointer input.
    pub idle: Duration,
    /// A Wayland idle inhibitor keeps the session active although there is
    /// no input. Only known on compositors with input notifications.
    pub inhibited: bool,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// Goes idle whenever there is no input (protocol version 2).
    Input,
    /// Stays awake while an idle inhibitor is active.
    Inhibitable,
}

#[derive(Debug, Default)]
struct Shared {
    /// When each notification went idle; `None` while awake.
    input_idle_since: Option<Instant>,
    inhibitable_idle_since: Option<Instant>,
    has_input: bool,
    /// Set when the monitor is dropped, to end the event thread.
    stop: bool,
    /// Why the event thread stopped.
    stopped: Option<String>,
}

impl Shared {
    fn reading(&self, now: Instant) -> IdleReading {
        let since = if self.has_input {
            self.input_idle_since
        } else {
            self.inhibitable_idle_since
        };
        IdleReading {
            idle: since.map_or(Duration::ZERO, |s| {
                now.saturating_duration_since(s) + NOTIFY_AFTER
            }),
            inhibited: self.has_input
                && self.input_idle_since.is_some()
                && self.inhibitable_idle_since.is_none(),
        }
    }
}

struct State {
    shared: Arc<Mutex<Shared>>,
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtIdleNotificationV1, Kind> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        kind: &Kind,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let since = match event {
            ext_idle_notification_v1::Event::Idled => Some(Instant::now()),
            ext_idle_notification_v1::Event::Resumed => None,
            _ => return,
        };
        let mut shared = lock(&state.shared);
        match kind {
            Kind::Input => shared.input_idle_since = since,
            Kind::Inhibitable => shared.inhibitable_idle_since = since,
        }
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlCallback);
delegate_noop!(State: ExtIdleNotifierV1);

/// Whether this is a Wayland session, where idle time comes from the
/// compositor rather than from X11.
pub fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

pub struct IdleMonitor {
    shared: Arc<Mutex<Shared>>,
    /// For the round trip that wakes the event thread to stop.
    conn: Connection,
    queue: QueueHandle<State>,
}

fn wayland_error(e: impl std::fmt::Display) -> PlatformError {
    PlatformError(format!("Wayland idle monitor: {e}"))
}

impl IdleMonitor {
    /// Connects to the compositor and subscribes to idle notifications.
    /// Fails when the compositor has no `ext_idle_notifier_v1`.
    pub fn start() -> Result<Self, PlatformError> {
        let conn = Connection::connect_to_env().map_err(wayland_error)?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(wayland_error)?;
        let qh = queue.handle();
        let seat: WlSeat = globals.bind(&qh, 1..=1, ()).map_err(wayland_error)?;
        let notifier: ExtIdleNotifierV1 = globals.bind(&qh, 1..=2, ()).map_err(|e| {
            wayland_error(format!("the compositor has no ext_idle_notifier_v1 ({e})"))
        })?;

        let timeout = NOTIFY_AFTER.as_millis() as u32;
        let has_input = notifier.version() >= 2;
        let shared = Arc::new(Mutex::new(Shared {
            has_input,
            ..Shared::default()
        }));
        let mut state = State {
            shared: shared.clone(),
        };
        let input = has_input
            .then(|| notifier.get_input_idle_notification(timeout, &seat, &qh, Kind::Input));
        let inhibitable = notifier.get_idle_notification(timeout, &seat, &qh, Kind::Inhibitable);
        queue.roundtrip(&mut state).map_err(wayland_error)?;

        std::thread::Builder::new()
            .name("pcw-wayland-idle".into())
            .spawn(move || {
                // Kept alive for as long as events are read.
                let _objects = (seat, notifier, input, inhibitable);
                while !lock(&state.shared).stop {
                    if let Err(e) = queue.blocking_dispatch(&mut state) {
                        lock(&state.shared).stopped = Some(e.to_string());
                        break;
                    }
                }
            })
            .map_err(wayland_error)?;

        Ok(Self {
            shared,
            conn,
            queue: qh,
        })
    }

    /// The current reading, or why the connection to the compositor ended.
    pub fn reading(&self) -> Result<IdleReading, PlatformError> {
        let shared = lock(&self.shared);
        if let Some(e) = &shared.stopped {
            return Err(wayland_error(format!("the connection ended: {e}")));
        }
        Ok(shared.reading(Instant::now()))
    }
}

impl Drop for IdleMonitor {
    fn drop(&mut self) {
        lock(&self.shared).stop = true;
        // The reply wakes the thread, which then sees `stop` and returns.
        // It is not waited for, so a hung compositor cannot block the drop.
        self.conn.display().sync(&self.queue, ());
        let _ = self.conn.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awake_reads_no_idle_time() {
        let shared = Shared {
            has_input: true,
            ..Shared::default()
        };
        assert_eq!(shared.reading(Instant::now()), IdleReading::default());
    }

    #[test]
    fn idle_time_counts_from_the_last_input() {
        let base = Instant::now();
        let shared = Shared {
            has_input: true,
            input_idle_since: Some(base),
            inhibitable_idle_since: Some(base),
            ..Shared::default()
        };
        let reading = shared.reading(base + Duration::from_secs(9));
        assert_eq!(reading.idle, Duration::from_secs(10));
        assert!(!reading.inhibited);
    }

    #[test]
    fn input_idle_while_the_plain_notification_is_awake_is_an_inhibitor() {
        let base = Instant::now();
        let shared = Shared {
            has_input: true,
            input_idle_since: Some(base),
            ..Shared::default()
        };
        let reading = shared.reading(base + Duration::from_secs(60));
        assert_eq!(reading.idle, Duration::from_secs(61));
        assert!(reading.inhibited);
    }

    #[test]
    fn without_input_notifications_the_plain_one_gives_the_idle_time() {
        let base = Instant::now();
        let mut shared = Shared {
            has_input: false,
            ..Shared::default()
        };
        assert_eq!(shared.reading(base), IdleReading::default());
        shared.inhibitable_idle_since = Some(base);
        let reading = shared.reading(base + Duration::from_secs(4));
        assert_eq!(reading.idle, Duration::from_secs(5));
        assert!(!reading.inhibited, "unknowable without input notifications");
    }
}
