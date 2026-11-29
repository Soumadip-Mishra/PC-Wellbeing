//! The tray icon and its quick view: today's total, the current app, the
//! next break, and quick actions. While the window is closed, PC Wellbeing
//! lives only here.

use std::sync::Mutex;

use jiff::Timestamp;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::logging::log_warn;
use crate::text;
use crate::tracking::{BreakView, Command, Live, TrackerHandle, TrackerStatus};

const TRAY_ID: &str = "main";
const TODAY: &str = "today";
const CURRENT: &str = "current";
const BREAK: &str = "break";
const OPEN: &str = "open";
const PAUSE: &str = "pause";
const SNOOZE: &str = "snooze";
const SKIP: &str = "skip";
const QUIT: &str = "quit";

/// Which items the menu has; a change rebuilds it, anything else only
/// updates the labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    /// Snooze minutes while a break is due.
    due: Option<i64>,
}

struct Items<R: Runtime> {
    shape: Shape,
    today: MenuItem<R>,
    current: MenuItem<R>,
    status: MenuItem<R>,
    pause: MenuItem<R>,
}

/// The tray's menu items, kept so labels can change in place.
pub struct TrayState<R: Runtime> {
    items: Mutex<Option<Items<R>>>,
}

struct Labels {
    today: String,
    current: String,
    status: String,
    pause: &'static str,
    can_pause: bool,
}

fn labels(live: &Live) -> Labels {
    let running = live.tracker == TrackerStatus::Running;
    let today = if running {
        text::today(&text::duration_mins(live.today_mins))
    } else {
        text::NOT_TRACKING.to_owned()
    };
    let current = match (&live.paused_until, &live.current) {
        (Some(until), _) => Timestamp::from_millisecond(*until).map_or_else(
            |_| text::NO_CURRENT.to_owned(),
            |at| text::paused_until(&text::clock_time(at, &live.time_zone)),
        ),
        (None, Some(app)) => text::current(&app.name, &text::duration_mins(app.today_mins)),
        (None, None) => text::NO_CURRENT.to_owned(),
    };
    let status = match live.breaks {
        BreakView::Off => text::BREAKS_OFF.to_owned(),
        BreakView::Paused => text::BREAKS_PAUSED.to_owned(),
        BreakView::Counting { next_in_mins, .. } => text::next_break(next_in_mins),
        BreakView::Due { .. } => text::BREAK_DUE.to_owned(),
    };
    Labels {
        today,
        current,
        status,
        pause: if live.paused_until.is_some() {
            text::RESUME
        } else {
            text::PAUSE_HOUR
        },
        can_pause: running,
    }
}

fn shape(live: &Live) -> Shape {
    Shape {
        due: match live.breaks {
            BreakView::Due { snooze_mins, .. } => Some(snooze_mins),
            _ => None,
        },
    }
}

fn build<R: Runtime>(app: &AppHandle<R>, live: &Live) -> tauri::Result<(Menu<R>, Items<R>)> {
    let l = labels(live);
    let shape = shape(live);
    let info = |id: &str, label: &str| MenuItem::with_id(app, id, label, false, None::<&str>);
    let today = info(TODAY, &l.today)?;
    let current = info(CURRENT, &l.current)?;
    let status = info(BREAK, &l.status)?;
    let open = MenuItem::with_id(app, OPEN, text::OPEN, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, PAUSE, l.pause, l.can_pause, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, text::QUIT, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;

    let snooze_skip = match shape.due {
        Some(mins) => Some((
            MenuItem::with_id(app, SNOOZE, text::snooze(mins), true, None::<&str>)?,
            MenuItem::with_id(app, SKIP, text::SKIP_BREAK, true, None::<&str>)?,
        )),
        None => None,
    };
    let mut entries: Vec<&dyn IsMenuItem<R>> = vec![&today, &current, &status];
    if let Some((snooze, skip)) = &snooze_skip {
        entries.push(snooze);
        entries.push(skip);
    }
    entries.extend([
        &separator as &dyn IsMenuItem<R>,
        &open,
        &pause,
        &separator2,
        &quit,
    ]);
    let menu = Menu::with_items(app, &entries)?;
    Ok((
        menu,
        Items {
            shape,
            today,
            current,
            status,
            pause,
        },
    ))
}

pub fn create<R: Runtime>(app: &AppHandle<R>, live: &Live) -> tauri::Result<()> {
    let (menu, items) = build(app, live)?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(text::APP_NAME)
        .menu(&menu)
        // A left click opens the window where the platform reports clicks
        // (Windows and macOS); on Linux every click opens the menu.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_main_window(tray.app_handle());
            }
        });
    tray = with_icon(app, tray);
    tray.build(app)?;
    app.manage(TrayState {
        items: Mutex::new(Some(items)),
    });
    Ok(())
}

/// The tray shows the ring without the app icon's tile, so it stays sharp at
/// 16 px. GNOME gets a white ring because its top bar is dark; macOS gets a
/// template image that the menu bar tints for light and dark. A KDE Plasma
/// panel follows the color scheme and may be light, so KDE, like Windows,
/// uses the full-color app icon. The sources are `tray-linux.svg` and
/// `tray-macos.svg` next to `app-icon.svg`.
#[cfg(target_os = "linux")]
fn with_icon<R: Runtime>(app: &AppHandle<R>, tray: TrayIconBuilder<R>) -> TrayIconBuilder<R> {
    use pcw_core::platform::linux_focus::Desktop;
    match (Desktop::current(), app.default_window_icon()) {
        (Desktop::Kde, Some(icon)) => tray.icon(icon.clone()),
        _ => tray.icon(tauri::include_image!("icons/tray-linux.png")),
    }
}

#[cfg(target_os = "macos")]
fn with_icon<R: Runtime>(_app: &AppHandle<R>, tray: TrayIconBuilder<R>) -> TrayIconBuilder<R> {
    tray.icon(tauri::include_image!("icons/tray-macos.png"))
        .icon_as_template(true)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn with_icon<R: Runtime>(app: &AppHandle<R>, tray: TrayIconBuilder<R>) -> TrayIconBuilder<R> {
    match app.default_window_icon() {
        Some(icon) => tray.icon(icon.clone()),
        None => tray,
    }
}

fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let send = |command| {
        if let Some(tracker) = app.try_state::<TrackerHandle>() {
            tracker.send(command);
        }
    };
    match id {
        OPEN => crate::show_main_window(app),
        PAUSE => {
            let paused = app
                .try_state::<TrackerHandle>()
                .is_some_and(|t| t.live().paused_until.is_some());
            let minutes = (!paused).then_some(60);
            if let Err(e) = crate::control::set_pause(app, minutes) {
                log_warn!("Could not change the pause: {e}");
            }
        }
        SNOOZE => send(Command::Snooze),
        SKIP => send(Command::Skip),
        QUIT => confirm_quit(app),
        _ => {}
    }
}

/// Shows the latest snapshot in the tray.
pub fn update<R: Runtime>(app: &AppHandle<R>, live: &Live) {
    let Some(state) = app.try_state::<TrayState<R>>() else {
        return;
    };
    let mut items = crate::lock(&state.items);
    let result = (|| -> tauri::Result<()> {
        match items.as_ref() {
            Some(current) if current.shape == shape(live) => {
                let l = labels(live);
                current.today.set_text(&l.today)?;
                current.current.set_text(&l.current)?;
                current.status.set_text(&l.status)?;
                current.pause.set_text(l.pause)?;
                current.pause.set_enabled(l.can_pause)?;
            }
            _ => {
                let (menu, built) = build(app, live)?;
                if let Some(tray) = app.tray_by_id(TRAY_ID) {
                    tray.set_menu(Some(menu))?;
                }
                *items = Some(built);
            }
        }
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            tray.set_tooltip(Some(labels(live).today))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        log_warn!("Could not update the tray: {e}");
    }
}

/// Asks before quitting, since tracking stops until the app opens again.
pub fn confirm_quit<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    app.dialog()
        .message(text::QUIT_BODY)
        .title(text::QUIT_TITLE)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            text::QUIT.to_owned(),
            text::CANCEL.to_owned(),
        ))
        .show(move |quit| {
            if quit {
                handle.exit(0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracking::CurrentApp;

    fn running() -> Live {
        Live {
            tracker: TrackerStatus::Running,
            today_mins: 252,
            current: Some(CurrentApp {
                app_id: "firefox".into(),
                name: "Firefox".into(),
                today_mins: 100,
            }),
            breaks: BreakView::Counting {
                used_mins: 37,
                next_in_mins: 23,
            },
            ..Live::new(TrackerStatus::Running)
        }
    }

    #[test]
    fn quick_view_labels() {
        let l = labels(&running());
        assert_eq!(l.today, "Today: 4h 12m");
        assert_eq!(l.current, "Now: Firefox, 1h 40m today");
        assert_eq!(l.status, "Next break in 23 min");
        assert_eq!(l.pause, text::PAUSE_HOUR);
        assert!(l.can_pause);

        let paused = Live {
            paused_until: Some(
                "2026-11-26T10:15:00Z"
                    .parse::<Timestamp>()
                    .unwrap()
                    .as_millisecond(),
            ),
            time_zone: "Asia/Kolkata".into(),
            breaks: BreakView::Paused,
            current: None,
            ..running()
        };
        let l = labels(&paused);
        assert_eq!(l.current, "Tracking paused until 3:45 PM");
        assert_eq!(l.pause, text::RESUME);
        assert_eq!(l.status, text::BREAKS_PAUSED);

        let stopped = labels(&Live::new(TrackerStatus::OtherTracker));
        assert_eq!(stopped.today, text::NOT_TRACKING);
        assert!(!stopped.can_pause);
    }

    #[test]
    fn a_due_break_changes_the_menu_shape() {
        let due = Live {
            breaks: BreakView::Due {
                used_mins: 60,
                snooze_mins: 10,
            },
            ..running()
        };
        assert_eq!(shape(&running()), Shape { due: None });
        assert_eq!(shape(&due), Shape { due: Some(10) });
        assert_eq!(labels(&due).status, text::BREAK_DUE);
    }
}
