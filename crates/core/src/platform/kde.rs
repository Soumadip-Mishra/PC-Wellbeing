//! KDE Plasma: focus from the bundled KWin script, idle time from the
//! Wayland compositor (or the screensaver service on X11), lock state from
//! the screensaver service, and idle inhibitors from PowerDevil.
//!
//! Wayland gives normal apps no way to see the focused window, and a KWin
//! script cannot be asked over D-Bus, so the script (`kwin-script/pc-wellbeing`)
//! pushes the focused app to this backend instead: whenever focus moves and
//! once a second. The backend serves `io.github.soumadipmishra.PCWellbeing.KWin1`
//! on the session bus, accepts reports only from KWin itself, and treats a
//! script that has gone quiet for [`STALE_AFTER`] as stopped.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};
use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};
use zbus::{Connection, wire::DynamicDeserialize};

use super::gnome::inhibitor_matches;
use super::linux_desktop::{DesktopEntry, data_dirs, find_desktop_file};
use super::wayland_idle::{IdleMonitor, IdleReading, is_wayland_session};
use super::{Platform, PlatformError, Window};
use crate::model::{AppId, Focus};

/// Plugin ID of the bundled KWin script.
pub const SCRIPT_ID: &str = "pc-wellbeing";

const SINK_BUS: &str = "io.github.soumadipmishra.PCWellbeing.KWin";
const SINK_PATH: &str = "/io/github/soumadipmishra/PCWellbeing/KWin";

/// The bus name KWin owns, and so the only sender reports are taken from.
pub const KWIN_BUS: &str = "org.kde.KWin";

const SCREENSAVER: &str = "org.freedesktop.ScreenSaver";
const SCREENSAVER_PATH: &str = "/ScreenSaver";

const POLICY_AGENT: &str = "org.kde.Solid.PowerManagement.PolicyAgent";

/// The script reports at least once a second; this much silence means it
/// is not running.
pub const STALE_AFTER: Duration = Duration::from_secs(5);

/// How often to try connecting to the compositor again after it failed.
const IDLE_RETRY: Duration = Duration::from_secs(30);

/// One report from the script. Every field is a string on the wire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Report {
    /// Desktop ID, window class, `system`, or empty for no focus.
    app_id: String,
    /// The window class, a fallback for the app's name.
    window_class: String,
    pid: String,
    title: String,
}

#[derive(Debug, Default)]
struct Latest {
    report: Option<Report>,
    received: Option<Instant>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Receives the script's reports.
struct FocusSink {
    latest: Arc<Mutex<Latest>>,
    /// KWin's unique bus name, looked up again when a report comes from a
    /// different one, since KWin may have restarted.
    kwin: Mutex<Option<OwnedUniqueName>>,
}

impl FocusSink {
    async fn is_kwin(&self, conn: &Connection, sender: Option<&str>) -> bool {
        let Some(sender) = sender else {
            return false;
        };
        if lock(&self.kwin)
            .as_ref()
            .is_some_and(|k| k.as_str() == sender)
        {
            return true;
        }
        let owner = match DBusProxy::new(conn).await {
            Ok(proxy) => proxy
                .get_name_owner(BusName::try_from(KWIN_BUS).expect("valid bus name"))
                .await
                .ok(),
            Err(_) => None,
        };
        let matches = owner.as_ref().is_some_and(|k| k.as_str() == sender);
        *lock(&self.kwin) = owner;
        matches
    }
}

#[zbus::interface(name = "io.github.soumadipmishra.PCWellbeing.KWin1")]
impl FocusSink {
    /// The focused app, from the KWin script.
    async fn set_focus(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
        app_id: String,
        window_class: String,
        pid: String,
        title: String,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.as_str());
        if !self.is_kwin(conn, sender).await {
            return Err(zbus::fdo::Error::AccessDenied(format!(
                "only {KWIN_BUS} may report the focused app"
            )));
        }
        *lock(&self.latest) = Latest {
            report: Some(Report {
                app_id,
                window_class,
                pid,
                title,
            }),
            received: Some(Instant::now()),
        };
        Ok(())
    }
}

/// What the latest report says about focus right now.
fn current_report(
    latest: &Latest,
    started: Instant,
    now: Instant,
) -> Result<Option<Report>, PlatformError> {
    match latest.received {
        Some(at) if now.saturating_duration_since(at) <= STALE_AFTER => {
            Ok(latest.report.clone().filter(|r| !r.app_id.is_empty()))
        }
        Some(_) => Err(PlatformError(
            "the PC Wellbeing KWin script stopped reporting the focused app".into(),
        )),
        // Give a script that is already running time to report once.
        None if now.saturating_duration_since(started) <= STALE_AFTER => Ok(None),
        None => Err(PlatformError(
            "the PC Wellbeing KWin script is not running".into(),
        )),
    }
}

/// Where idle time comes from.
enum IdleSource {
    /// The compositor, on Wayland. `None` after it failed, until the retry.
    Wayland {
        monitor: Option<IdleMonitor>,
        error: Option<(PlatformError, Instant)>,
    },
    /// The screensaver service, on X11.
    ScreenSaver,
}

impl IdleSource {
    fn new() -> Self {
        if !is_wayland_session() {
            return Self::ScreenSaver;
        }
        match IdleMonitor::start() {
            Ok(monitor) => Self::Wayland {
                monitor: Some(monitor),
                error: None,
            },
            Err(e) => Self::Wayland {
                monitor: None,
                error: Some((e, Instant::now())),
            },
        }
    }

    /// The compositor's reading, reconnecting at most every [`IDLE_RETRY`]
    /// after a failure. `None` on X11.
    fn wayland(&mut self) -> Option<Result<IdleReading, PlatformError>> {
        let Self::Wayland { monitor, error } = self else {
            return None;
        };
        if let Some(m) = monitor {
            match m.reading() {
                Ok(reading) => return Some(Ok(reading)),
                Err(e) => {
                    *monitor = None;
                    *error = Some((e, Instant::now()));
                }
            }
        }
        if let Some((e, at)) = error
            && at.elapsed() < IDLE_RETRY
        {
            return Some(Err(e.clone()));
        }
        Some(match IdleMonitor::start() {
            Ok(m) => {
                let reading = m.reading();
                *monitor = Some(m);
                *error = None;
                reading
            }
            Err(e) => {
                *error = Some((e.clone(), Instant::now()));
                Err(e)
            }
        })
    }
}

#[zbus::proxy(
    interface = "org.kde.Solid.PowerManagement.PolicyAgent",
    default_service = "org.kde.Solid.PowerManagement.PolicyAgent",
    default_path = "/org/kde/Solid/PowerManagement/PolicyAgent"
)]
trait PolicyAgent {
    /// What ("sleep", "idle", colon-separated), who, why, mode and flags
    /// of each active inhibition. Plasma 6.5 and later.
    #[zbus(property(emits_changed_signal = "false"))]
    fn active_inhibitions(&self) -> zbus::Result<Vec<(String, String, String, String, u32)>>;

    /// Who and why of each active inhibition, of any kind. Deprecated, but
    /// the only list before Plasma 6.5.
    fn list_inhibitions(&self) -> zbus::Result<Vec<Vec<String>>>;
}

pub struct Kde {
    conn: Connection,
    latest: Arc<Mutex<Latest>>,
    started: Instant,
    idle: IdleSource,
    /// The `applications` folders, for app names.
    app_dirs: Vec<PathBuf>,
    /// App names by app ID, from desktop entries.
    names: HashMap<String, Option<String>>,
}

impl Kde {
    /// Connects to the session bus and starts receiving the script's
    /// reports. Fails when another program already receives them.
    pub fn connect() -> Result<Self, PlatformError> {
        let latest = Arc::new(Mutex::new(Latest::default()));
        let sink = FocusSink {
            latest: latest.clone(),
            kwin: Mutex::new(None),
        };
        let conn = zbus::block_on(async {
            let conn = Connection::session().await?;
            conn.object_server().at(SINK_PATH, sink).await?;
            let reply = conn
                .request_name_with_flags(SINK_BUS, RequestNameFlags::DO_NOT_QUEUE)
                .await?;
            Ok::<_, zbus::Error>((conn, reply))
        });
        let (conn, reply) = conn?;
        if !matches!(
            reply,
            RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
        ) {
            return Err(PlatformError(format!(
                "another program already receives the focused app on {SINK_BUS}"
            )));
        }
        Ok(Self {
            conn,
            latest,
            started: Instant::now(),
            idle: IdleSource::new(),
            app_dirs: data_dirs()
                .into_iter()
                .map(|d| d.join("applications"))
                .collect(),
            names: HashMap::new(),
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

    /// The app's name from its desktop entry, cached.
    fn desktop_name(&mut self, app_id: &str) -> Option<String> {
        if let Some(name) = self.names.get(app_id) {
            return name.clone();
        }
        let name = (!app_id.contains('/'))
            .then(|| find_desktop_file(&self.app_dirs, app_id))
            .flatten()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| DesktopEntry::parse(&text).name);
        self.names.insert(app_id.to_owned(), name.clone());
        name
    }

    fn window(&mut self, report: Report) -> Window {
        let name = if report.app_id == AppId::system().as_str() {
            "System".to_owned()
        } else {
            self.desktop_name(&report.app_id)
                .or_else(|| (!report.window_class.is_empty()).then(|| report.window_class.clone()))
                .unwrap_or_else(|| report.app_id.clone())
        };
        Window {
            focus: Focus {
                app_id: AppId::new(report.app_id),
                title: (!report.title.is_empty()).then_some(report.title),
            },
            name,
            pid: report.pid.parse().ok().filter(|&pid| pid != 0),
        }
    }

    /// Who holds each active idle inhibition, from PowerDevil.
    fn idle_inhibitors(&self) -> Result<Vec<String>, PlatformError> {
        zbus::block_on(async {
            let agent = PolicyAgentProxy::builder(&self.conn)
                .cache_properties(zbus::proxy::CacheProperties::No)
                .build()
                .await?;
            match agent.active_inhibitions().await {
                Ok(list) => Ok(list
                    .into_iter()
                    .filter(|(what, ..)| what.split(':').any(|w| w == "idle"))
                    .map(|(_, who, ..)| who)
                    .collect()),
                Err(_) => Ok(agent
                    .list_inhibitions()
                    .await?
                    .into_iter()
                    .filter_map(|entry| entry.into_iter().next())
                    .collect()),
            }
        })
        .map_err(|e: zbus::Error| PlatformError(format!("{POLICY_AGENT}: {e}")))
    }
}

impl Drop for Kde {
    fn drop(&mut self) {
        // Free the name at once for a tracker started next.
        let _ = zbus::block_on(self.conn.release_name(SINK_BUS));
    }
}

impl Platform for Kde {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        let report = current_report(&lock(&self.latest), self.started, Instant::now())?;
        Ok(report.map(|r| self.window(r)))
    }

    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        match self.idle.wayland() {
            Some(reading) => reading.map(|r| r.idle),
            None => {
                let ms: u32 = self.call(
                    SCREENSAVER,
                    SCREENSAVER_PATH,
                    SCREENSAVER,
                    "GetSessionIdleTime",
                )?;
                Ok(Duration::from_millis(ms.into()))
            }
        }
    }

    fn locked(&mut self) -> Result<bool, PlatformError> {
        self.call(SCREENSAVER, SCREENSAVER_PATH, SCREENSAVER, "GetActive")
    }

    /// A Wayland idle inhibitor only works while its window is visible, so
    /// it is credited to the focused app, as on GNOME.
    fn keeps_awake(&mut self, window: &Window) -> Result<bool, PlatformError> {
        if let Some(Ok(reading)) = self.idle.wayland()
            && reading.inhibited
        {
            return Ok(true);
        }
        let app_id = window.focus.app_id.as_str();
        Ok(self
            .idle_inhibitors()?
            .iter()
            .any(|inhibitor| inhibitor_matches(app_id, inhibitor)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(app_id: &str) -> Report {
        Report {
            app_id: app_id.into(),
            window_class: "Class".into(),
            pid: "42".into(),
            title: "Title".into(),
        }
    }

    #[test]
    fn a_fresh_report_is_the_focus() {
        let start = Instant::now();
        let latest = Latest {
            report: Some(report("org.kde.konsole")),
            received: Some(start),
        };
        let now = start + Duration::from_secs(2);
        assert_eq!(
            current_report(&latest, start, now),
            Ok(Some(report("org.kde.konsole")))
        );
    }

    #[test]
    fn an_empty_app_id_is_no_focus() {
        let start = Instant::now();
        let latest = Latest {
            report: Some(report("")),
            received: Some(start),
        };
        assert_eq!(current_report(&latest, start, start), Ok(None));
    }

    #[test]
    fn a_stale_report_is_an_error() {
        let start = Instant::now();
        let latest = Latest {
            report: Some(report("org.kde.konsole")),
            received: Some(start),
        };
        let now = start + STALE_AFTER + Duration::from_secs(1);
        assert!(current_report(&latest, start, now).is_err());
    }

    #[test]
    fn no_report_yet_is_no_focus_until_the_grace_period_ends() {
        let start = Instant::now();
        let latest = Latest::default();
        assert_eq!(
            current_report(&latest, start, start + Duration::from_secs(1)),
            Ok(None)
        );
        assert!(
            current_report(&latest, start, start + STALE_AFTER + Duration::from_secs(1)).is_err()
        );
    }
}
