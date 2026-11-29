//! PC Wellbeing desktop app: a tray app that tracks on a background thread
//! and shows the dashboard window on demand.

// No console window next to the app in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod control;
mod export;
mod icons;
mod logging;
mod maintenance;
mod reminders;
mod text;
mod tracking;
mod tray;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::SignedDuration;
use pcw_core::categories::{self, Guess};
use pcw_core::permissions::{self, AUTOSTART_FLAG, Context, Permission};
use pcw_core::settings::{self, Settings};
use pcw_core::storage::Storage;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WindowEvent};

use crate::logging::{log_info, log_warn};
use crate::tracking::{Listener, Live, TrackerHandle, TrackerStatus};

const MAIN_WINDOW: &str = "main";
/// The event that carries [`Live`] snapshots to the UI.
const LIVE_EVENT: &str = "live";

/// The UI's connection, used for reports and the user's own edits such as
/// categories and settings. The tracker thread writes spans through its own.
pub struct AppState {
    db: Mutex<Storage>,
    /// Guesses categories for apps the user has not categorized.
    guess: Mutex<Box<dyn Guess + Send>>,
    permissions: Vec<Box<dyn Permission>>,
    /// Whether the desktop shows tray icons; without one, closing the
    /// window minimizes it.
    has_tray: bool,
}

/// Locks a mutex, recovering the data if a panicking thread poisoned it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows, restores and focuses the dashboard window. On macOS the app gets
/// a Dock icon and an app menu while the window is open.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    set_in_dock(app, true);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Hides the dashboard window, leaving the tray or menu bar icon.
fn hide_main_window<R: Runtime>(window: &tauri::Window<R>) {
    let _ = window.hide();
    set_in_dock(window.app_handle(), false);
}

/// On macOS, switches between a regular app with a Dock icon (while the
/// window is open) and a menu bar app without one (while it is hidden).
/// The bundle starts as the latter (`LSUIElement`), so starting at login
/// shows no Dock icon at all.
#[cfg(target_os = "macos")]
fn set_in_dock<R: Runtime>(app: &AppHandle<R>, in_dock: bool) {
    use tauri::ActivationPolicy;
    let policy = if in_dock {
        ActivationPolicy::Regular
    } else {
        ActivationPolicy::Accessory
    };
    if let Err(e) = app.set_activation_policy(policy) {
        log_warn!("Could not change the Dock icon: {e}");
    }
}

#[cfg(not(target_os = "macos"))]
fn set_in_dock<R: Runtime>(_app: &AppHandle<R>, _in_dock: bool) {}

/// Sends what the tracker thread reports to the tray, the window and the
/// notification server.
struct UiListener {
    app: AppHandle,
}

impl Listener for UiListener {
    fn live_changed(&self, live: &Live) {
        tray::update(&self.app, live);
        let _ = self.app.emit(LIVE_EVENT, live);
    }

    fn break_due(&self, used: SignedDuration, snooze: SignedDuration) {
        reminders::break_due(&self.app, used, snooze);
    }

    fn break_taken(&self) {
        reminders::break_taken(&self.app);
    }
}

/// A focus helper shipped with the app as `<folder>/<name>`, or in
/// development the copy in the repository: the GNOME Shell extension or the
/// KWin script.
#[cfg(target_os = "linux")]
fn bundled_helper<R: Runtime>(app: &AppHandle<R>, folder: &str, name: &str) -> Option<PathBuf> {
    let bundled = app
        .path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join(folder).join(name));
    let repo = cfg!(debug_assertions).then(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(folder)
            .join(name)
    });
    [bundled, repo]
        .into_iter()
        .flatten()
        .find(|dir| dir.join("metadata.json").is_file())
}

#[cfg(target_os = "linux")]
fn extension_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    bundled_helper(
        app,
        "gnome-extension",
        pcw_core::platform::gnome::EXTENSION_UUID,
    )
}

#[cfg(target_os = "linux")]
fn kwin_script_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    bundled_helper(app, "kwin-script", pcw_core::platform::kde::SCRIPT_ID)
}

#[cfg(not(target_os = "linux"))]
fn extension_dir<R: Runtime>(_app: &AppHandle<R>) -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "linux"))]
fn kwin_script_dir<R: Runtime>(_app: &AppHandle<R>) -> Option<PathBuf> {
    None
}

/// Started from an AppImage, which installs nothing itself, the app adds
/// itself to the app menu, and points the entry at the AppImage again after
/// it was moved.
#[cfg(target_os = "linux")]
fn install_menu_entry() {
    use pcw_core::platform::linux_session;
    let Some(appimage) = permissions::running_appimage() else {
        return;
    };
    let icon = include_bytes!("../icons/128x128@2x.png");
    match linux_session::install_menu_entry(&appimage, icon) {
        Ok(true) => log_info!("Added {} to the app menu.", appimage.display()),
        Ok(false) => {}
        Err(e) => log_warn!("Could not add the AppImage to the app menu: {e}"),
    }
}

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second launch only shows the running app. A
        // launch by the login item is ignored: on macOS registering it
        // starts a copy right away, while the app is already running.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().any(|arg| arg == AUTOSTART_FLAG) {
                show_main_window(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol(icons::SCHEME, icons::handle)
        .setup(|app| {
            logging::init(pcw_core::paths::log_dir()?);
            log_info!("PC Wellbeing {} starting.", env!("CARGO_PKG_VERSION"));

            let db_path = pcw_core::paths::default_db_path()?;
            let mut db = Storage::open(&db_path)?;
            db.calendar_or_default()?;
            let saved = Settings::load(&db).unwrap_or_else(|e| {
                log_warn!("Stored settings are invalid, using the defaults: {e}");
                Settings::default()
            });
            let onboarded = settings::onboarded(&db).unwrap_or(false);
            let has_tray = permissions::has_tray();
            if !has_tray {
                log_info!("No tray found: closing the window minimizes it.");
            }
            let context = Context {
                extension_dir: extension_dir(app.handle()),
                kwin_script_dir: kwin_script_dir(app.handle()),
                executable: Context::current_executable()?,
            };
            app.manage(AppState {
                db: Mutex::new(db),
                guess: Mutex::new(categories::system_guesser()),
                permissions: permissions::system_permissions(&context),
                has_tray,
            });
            app.manage(icons::Icons::new());
            tray::create(app.handle(), &Live::new(TrackerStatus::Starting))?;
            reminders::init(app.handle());
            app.manage(TrackerHandle::spawn(
                db_path,
                UiListener {
                    app: app.handle().clone(),
                },
            )?);
            maintenance::spawn(app.handle().clone())?;
            control::apply_theme(app.handle(), saved.theme);

            // At login the app starts in the tray; the first-run setup and
            // a manual launch open the window. Without a tray it starts
            // minimized, so the launcher brings it back.
            let at_login = std::env::args().any(|arg| arg == AUTOSTART_FLAG);
            if !at_login || !onboarded {
                show_main_window(app.handle());
            } else if has_tray {
                // `tauri dev` ignores the bundle's LSUIElement.
                set_in_dock(app.handle(), false);
            } else if !has_tray && let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                let _ = window.show();
                let _ = window.minimize();
            }

            // Checked off the main thread: D-Bus calls and gsettings.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                #[cfg(target_os = "linux")]
                install_menu_entry();
                let state = handle.state::<AppState>();
                for permission in &state.permissions {
                    log_info!(
                        "Permission {}: {}.",
                        permission.id().as_str(),
                        permission.status().as_str()
                    );
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps tracking; Quit lives in the tray, or
            // in the app menu when there is no tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let has_tray = window
                    .app_handle()
                    .try_state::<AppState>()
                    .is_none_or(|state| state.has_tray);
                if has_tray {
                    hide_main_window(window);
                } else {
                    let _ = window.minimize();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::day_report,
            commands::app_detail,
            commands::week_report,
            commands::categories_report,
            commands::set_app_category,
            commands::set_app_excluded,
            control::live_status,
            control::get_settings,
            control::save_settings,
            control::pause_tracking,
            control::snooze_break,
            control::skip_break,
            control::calendar_settings,
            control::time_zones,
            control::save_calendar,
            control::permissions,
            control::grant_permission,
            control::set_start_at_login,
            control::onboarding_status,
            control::finish_onboarding,
            control::export_data,
            control::export_logs,
            control::delete_all_data,
            control::request_quit
        ])
        .build(tauri::generate_context!())
        .expect("PC Wellbeing failed to start");

    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(tracker) = app.try_state::<TrackerHandle>()
        {
            tracker.stop();
            log_info!("PC Wellbeing quit.");
        }
    });
}
