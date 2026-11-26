//! PC Wellbeing desktop app: a tray app that tracks on a background thread
//! and shows the dashboard window on demand.

// No console window next to the app in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod icons;
mod tracking;
mod tray;

use std::sync::{Mutex, MutexGuard, PoisonError};

use pcw_core::storage::Storage;
use tauri::{AppHandle, Manager, RunEvent, Runtime, WindowEvent};

use crate::tracking::TrackerHandle;

const MAIN_WINDOW: &str = "main";

/// The UI's read connection. The tracker thread writes through its own.
pub struct AppState {
    db: Mutex<Storage>,
}

/// Locks a mutex, recovering the data if a panicking thread poisoned it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows, restores and focuses the dashboard window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second launch only shows the running app.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .register_uri_scheme_protocol(icons::SCHEME, icons::handle)
        .setup(|app| {
            let db_path = pcw_core::paths::default_db_path()?;
            let mut db = Storage::open(&db_path)?;
            db.calendar_or_default()?;
            app.manage(AppState { db: Mutex::new(db) });
            app.manage(icons::Icons::new());
            app.manage(TrackerHandle::spawn(db_path)?);
            tray::create(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps tracking; Quit lives in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::day_report,
            commands::tracker_status
        ])
        .build(tauri::generate_context!())
        .expect("PC Wellbeing failed to start");

    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(tracker) = app.try_state::<TrackerHandle>()
        {
            tracker.stop();
        }
    });
}
