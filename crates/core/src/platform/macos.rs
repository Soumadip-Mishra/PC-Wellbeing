//! macOS 13 and later: focus from NSWorkspace, idle time from the window
//! server's input counters, lock state from the login session, and window
//! titles through the Accessibility API, plus the small helpers the other
//! macOS modules share.
//!
//! An app's identity is its bundle ID. NSWorkspace only updates the
//! frontmost app while the main thread's run loop turns: the desktop app
//! runs one for its windows, and `pcw-cli` turns it between polls with
//! [`run_main_loop`]. Every call here is a short blocking call, so the
//! backend can be polled from a plain thread like the GNOME one.

use std::collections::HashMap;
use std::ptr::NonNull;
use std::time::Duration;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXError, AXIsProcessTrusted, AXUIElement};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFRetained, CFRunLoop, CFString, CFType, kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEventSource, CGEventSourceStateID, CGEventType, CGSessionCopyCurrentDictionary,
};
use objc2_foundation::{NSBundle, NSString, NSURL};

use super::macos_apps::{self, Role};
use super::{Platform, PlatformError, Window};
use crate::model::{AppId, Focus};

/// `kCGAnyInputEventType`, which the bindings do not export: any keyboard,
/// pointer or tablet event.
const ANY_INPUT_EVENT: CGEventType = CGEventType(u32::MAX);

/// How long an Accessibility call may wait for an app that does not answer.
/// The system default is 6 s, which would stall tracking behind a hung app.
const AX_TIMEOUT_SECS: f32 = 0.25;

/// Turns the current thread's run loop for up to `timeout`, or until a
/// source on it fires. Called on the main thread, it lets NSWorkspace
/// notice app switches in a program without an AppKit event loop.
pub fn run_main_loop(timeout: Duration) {
    // SAFETY: plain call; the default mode constant is always present.
    unsafe {
        CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, timeout.as_secs_f64(), true);
    }
}

/// The path of a file URL.
pub(crate) fn url_path(url: &NSURL) -> Option<String> {
    url.path().map(|p| p.to_string())
}

/// Whether this program runs from an app bundle, which Start at login and
/// notifications need. `cargo run` and `pcw-cli` do not.
pub(crate) fn is_bundled() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

/// Opens a URL, such as a page of System Settings, with its default app.
pub(crate) fn open_url(url: &str) -> bool {
    NSURL::URLWithString(&NSString::from_str(url))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}

/// The bundle ID of the app bundle at `path`, if it has one.
pub(crate) fn bundle_id_at(path: &str) -> Option<String> {
    autoreleasepool(|_| {
        NSBundle::bundleWithPath(&NSString::from_str(path))?
            .bundleIdentifier()
            .map(|id| id.to_string())
    })
}

/// Reads one Accessibility attribute of `element`.
fn ax_attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = std::ptr::null();
    let attribute = CFString::from_static_str(name);
    // SAFETY: `value` outlives the call, which stores a +1 reference in it on
    // success; CFRetained takes over that reference.
    unsafe {
        if element.copy_attribute_value(&attribute, NonNull::from(&mut value)) != AXError::Success {
            return None;
        }
        NonNull::new(value.cast_mut()).map(|v| CFRetained::from_raw(v))
    }
}

/// The title of `pid`'s focused window, through the Accessibility API.
/// `None` without the Accessibility permission, for windows without a
/// title, and for apps that do not answer in time.
fn focused_window_title(pid: i32) -> Option<String> {
    // SAFETY: plain calls; the element is owned by CFRetained.
    unsafe {
        if !AXIsProcessTrusted() {
            return None;
        }
        let app = AXUIElement::new_application(pid);
        app.set_messaging_timeout(AX_TIMEOUT_SECS);
        let window = ax_attribute(&app, "AXFocusedWindow")?
            .downcast::<AXUIElement>()
            .ok()?;
        let title = ax_attribute(&window, "AXTitle")?
            .downcast::<CFString>()
            .ok()?
            .to_string();
        let title = title.trim();
        (!title.is_empty()).then(|| title.to_owned())
    }
}

/// What the focused-window poll learns about the frontmost app.
struct Frontmost {
    pid: i32,
    bundle_id: Option<String>,
    name: Option<String>,
    /// The app's bundle, or its program when it has none.
    path: Option<String>,
}

impl Frontmost {
    fn read(app: &NSRunningApplication) -> Self {
        let path = app
            .bundleURL()
            .or_else(|| app.executableURL())
            .and_then(|url| url_path(&url));
        Self {
            pid: app.processIdentifier(),
            bundle_id: app.bundleIdentifier().map(|id| id.to_string()),
            name: app.localizedName().map(|n| n.to_string()),
            path,
        }
    }
}

fn frontmost() -> Option<Frontmost> {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| Frontmost::read(&app))
    })
}

/// The NSWorkspace, window server and Accessibility sources.
pub struct Macos {
    record_titles: bool,
    /// Display names by app ID, so a renamed bundle keeps one name per run.
    names: HashMap<AppId, String>,
}

impl Macos {
    pub fn new() -> Self {
        Self {
            record_titles: false,
            names: HashMap::new(),
        }
    }
}

impl Default for Macos {
    fn default() -> Self {
        Self::new()
    }
}

impl Platform for Macos {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        // No frontmost app happens briefly while apps launch or quit.
        let Some(front) = frontmost() else {
            return Ok(None);
        };
        let pid = u32::try_from(front.pid).ok();
        match macos_apps::role(front.bundle_id.as_deref()) {
            Role::Lock => Ok(None),
            Role::System => Ok(Some(Window {
                focus: Focus::app(AppId::system()),
                name: "System".to_owned(),
                pid,
            })),
            Role::App => {
                let Some(app_id) = front.bundle_id.clone().or(front.path.clone()) else {
                    return Ok(Some(Window {
                        pid,
                        ..Window::unknown()
                    }));
                };
                let app_id = AppId::new(app_id);
                let name = self
                    .names
                    .entry(app_id.clone())
                    .or_insert_with(|| {
                        macos_apps::app_name(front.name.as_deref(), front.path.as_deref())
                    })
                    .clone();
                let title = if self.record_titles {
                    focused_window_title(front.pid)
                } else {
                    None
                };
                Ok(Some(Window {
                    focus: Focus { app_id, title },
                    name,
                    pid,
                }))
            }
        }
    }

    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        let secs = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::CombinedSessionState,
            ANY_INPUT_EVENT,
        );
        Duration::try_from_secs_f64(secs)
            .map_err(|_| PlatformError(format!("the window server reported {secs} s idle")))
    }

    fn locked(&mut self) -> Result<bool, PlatformError> {
        // The login window in front also means locked, should the session
        // state lag behind.
        let login_window_in_front =
            frontmost().is_some_and(|f| macos_apps::role(f.bundle_id.as_deref()) == Role::Lock);
        Ok(login_window_in_front || session_locked()?)
    }

    /// macOS knows which app prevents display sleep, but a video with sound
    /// is already credited through [`super::BackgroundSource::playing`], and
    /// a silent one rarely runs for long without input. Like on Windows,
    /// nothing more is reported rather than risk inflating screen time.
    fn keeps_awake(&mut self, _window: &Window) -> Result<bool, PlatformError> {
        Ok(false)
    }

    fn set_record_titles(&mut self, on: bool) {
        self.record_titles = on;
    }
}

/// Whether the screen is locked, or the session is switched away from with
/// fast user switching.
fn session_locked() -> Result<bool, PlatformError> {
    let session = CGSessionCopyCurrentDictionary()
        .ok_or_else(|| PlatformError("no login session for this process".into()))?;
    // SAFETY: the session dictionary maps CFString keys to CF values.
    let session: &CFDictionary<CFString, CFType> = unsafe { session.cast_unchecked() };
    let flag = |key: &'static str| {
        session
            .get(&CFString::from_static_str(key))
            .and_then(|v| v.downcast::<CFBoolean>().ok())
            .map(|b| b.as_bool())
    };
    let screen_locked = flag("CGSSessionScreenIsLocked").unwrap_or(false);
    let on_console = flag("kCGSSessionOnConsoleKey").unwrap_or(true);
    Ok(screen_locked || !on_console)
}
