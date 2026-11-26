//! Break reminder notifications, with Snooze and Skip buttons where the
//! notification server shows actions (GNOME does). A click on the
//! notification itself opens the window. When notifications are off, the
//! reminder still shows in the tray and in the window.

use jiff::SignedDuration;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::{Action, ActionType, NotificationExt};

use crate::logging::log_warn;
use crate::text;
use crate::tracking::{Command, TrackerHandle};

/// One reminder at a time: a new one replaces the last.
const BREAK_ID: i32 = 1;
const ACTION_TYPE: &str = "break";
const SNOOZE: &str = "snooze";
const SKIP: &str = "skip";

/// Routes notification buttons to the tracker. Call once at startup.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let registered = app.notification().on_action(move |action| {
        let command = match action.action_id() {
            SNOOZE => Command::Snooze,
            SKIP => Command::Skip,
            // A click on the notification itself.
            _ => {
                crate::show_main_window(&handle);
                return;
            }
        };
        if let Some(tracker) = handle.try_state::<TrackerHandle>() {
            tracker.send(command);
        }
    });
    if let Err(e) = registered {
        log_warn!("Notification buttons are unavailable: {e}");
    }
}

pub fn break_due<R: Runtime>(app: &AppHandle<R>, used: SignedDuration, snooze: SignedDuration) {
    let notification = app.notification();
    // Registered each time so the Snooze label follows the setting.
    let _ = notification.register_action_types(vec![
        ActionType::builder(ACTION_TYPE)
            .actions(vec![
                Action::builder(SNOOZE, text::snooze(snooze.as_mins())).build(),
                Action::builder(SKIP, text::SKIP_BREAK).build(),
            ])
            .build(),
    ]);
    let shown = notification
        .builder()
        .id(BREAK_ID)
        .title(text::BREAK_TITLE)
        .body(text::break_body(&text::duration_mins(used.as_mins())))
        .action_type_id(ACTION_TYPE)
        .show();
    if let Err(e) = shown {
        log_warn!("Could not show the break reminder: {e}");
    }
}

/// Closes a reminder that is still showing after the user took a break.
pub fn break_taken<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.notification().remove_active(vec![BREAK_ID]);
}
