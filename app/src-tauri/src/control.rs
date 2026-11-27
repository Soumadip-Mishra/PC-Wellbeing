//! Commands for Settings, onboarding, breaks and the user's data. Report
//! commands live in `commands.rs`.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};
use pcw_core::calendar::{Calendar, CalendarConfig, weekday_from_offset};
use pcw_core::permissions::{Permission, PermissionId};
use pcw_core::settings::{self, Settings, Theme};
use pcw_core::tracker::TrackerSettings;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_dialog::DialogExt;

use crate::export::{self, Format};
use crate::logging::{self, log_info};
use crate::tracking::{Command, Live, TrackerHandle};
use crate::{AppState, MAIN_WINDOW, lock, text};

/// The longest pause the UI offers.
const MAX_PAUSE_MINS: i64 = 24 * 60;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn live_status(tracker: State<'_, TrackerHandle>) -> Live {
    tracker.live()
}

/// The Settings screen's values, flat and in whole units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    breaks_enabled: bool,
    break_interval_mins: i64,
    snooze_mins: i64,
    idle_mins: u64,
    record_titles: bool,
    cpu_percent: f64,
    theme: String,
    retention_days: u32,
}

impl From<&Settings> for SettingsDto {
    fn from(s: &Settings) -> Self {
        Self {
            breaks_enabled: s.breaks.enabled,
            break_interval_mins: s.breaks.interval.as_mins(),
            snooze_mins: s.breaks.snooze.as_mins(),
            idle_mins: s.tracker.idle_threshold.as_secs() / 60,
            record_titles: s.tracker.record_titles,
            cpu_percent: s.tracker.cpu_threshold,
            theme: s.theme.as_str().to_owned(),
            retention_days: s.retention_days,
        }
    }
}

impl TryFrom<SettingsDto> for Settings {
    type Error = String;

    fn try_from(dto: SettingsDto) -> Result<Self, String> {
        Ok(Self {
            tracker: TrackerSettings {
                idle_threshold: std::time::Duration::from_secs(dto.idle_mins.saturating_mul(60)),
                cpu_threshold: dto.cpu_percent,
                record_titles: dto.record_titles,
            },
            breaks: pcw_core::breaks::BreakConfig {
                enabled: dto.breaks_enabled,
                interval: SignedDuration::from_mins(dto.break_interval_mins),
                snooze: SignedDuration::from_mins(dto.snooze_mins),
            },
            theme: Theme::parse(&dto.theme)
                .ok_or_else(|| format!("unknown theme {:?}", dto.theme))?,
            retention_days: dto.retention_days,
        })
    }
}

/// Follows the theme setting in the window's title bar too.
pub fn apply_theme<R: Runtime>(app: &AppHandle<R>, theme: Theme) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.set_theme(match theme {
            Theme::System => None,
            Theme::Light => Some(tauri::Theme::Light),
            Theme::Dark => Some(tauri::Theme::Dark),
        });
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    let db = lock(&state.db);
    Settings::load(&db)
        .map(|s| SettingsDto::from(&s))
        .map_err(err)
}

/// Saves every setting; the tracker and break timer apply them right away.
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    tracker: State<'_, TrackerHandle>,
    settings: SettingsDto,
) -> Result<(), String> {
    let settings = Settings::try_from(settings)?;
    settings.save(&mut lock(&state.db)).map_err(err)?;
    tracker.send(Command::Reload);
    apply_theme(&app, settings.theme);
    // Shortening the history applies now, not at the next hourly cleanup.
    crate::maintenance::clean_up(&app);
    Ok(())
}

/// Pauses tracking for `minutes`, or resumes it with `None`.
pub fn set_pause<R: Runtime>(app: &AppHandle<R>, minutes: Option<i64>) -> Result<(), String> {
    let until = match minutes {
        Some(m) if (1..=MAX_PAUSE_MINS).contains(&m) => {
            Some(Timestamp::now() + SignedDuration::from_mins(m))
        }
        Some(m) => {
            return Err(format!(
                "a pause must be 1 to {MAX_PAUSE_MINS} minutes, got {m}"
            ));
        }
        None => None,
    };
    let state = app.state::<AppState>();
    settings::set_paused_until(&lock(&state.db), until).map_err(err)?;
    if let Some(tracker) = app.try_state::<TrackerHandle>() {
        tracker.send(Command::Reload);
    }
    match minutes {
        Some(m) => log_info!("Tracking paused for {m} minutes."),
        None => log_info!("Tracking resumed."),
    }
    Ok(())
}

#[tauri::command]
pub async fn pause_tracking(app: AppHandle, minutes: Option<i64>) -> Result<(), String> {
    set_pause(&app, minutes)
}

#[tauri::command]
pub fn snooze_break(tracker: State<'_, TrackerHandle>) {
    tracker.send(Command::Snooze);
}

#[tauri::command]
pub fn skip_break(tracker: State<'_, TrackerHandle>) {
    tracker.send(Command::Skip);
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarConfigDto {
    time_zone: String,
    /// Such as "Asia/Kolkata (GMT+05:30)".
    zone_label: String,
    day_start_minutes: u16,
    /// 0 for Monday to 6 for Sunday.
    week_start: i8,
}

impl CalendarConfigDto {
    fn new(config: &CalendarConfig, now: Timestamp) -> Self {
        Self {
            time_zone: config.time_zone().to_owned(),
            zone_label: config.zone_label(now),
            day_start_minutes: config.day_start_minutes(),
            week_start: config.week_start().to_monday_zero_offset(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCalendarDto {
    /// The first day the change applies to, `YYYY-MM-DD`.
    effective_date: String,
    config: CalendarConfigDto,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarDto {
    current: CalendarConfigDto,
    pending: Option<PendingCalendarDto>,
}

fn calendar_dto(calendar: &Calendar, now: Timestamp) -> CalendarDto {
    let pending = calendar
        .history()
        .filter(|(from, _)| *from > now)
        .last()
        .map(|(from, config)| PendingCalendarDto {
            effective_date: calendar.day_of(from).to_string(),
            config: CalendarConfigDto::new(config, now),
        });
    CalendarDto {
        current: CalendarConfigDto::new(calendar.config_at(now), now),
        pending,
    }
}

#[tauri::command]
pub async fn calendar_settings(state: State<'_, AppState>) -> Result<CalendarDto, String> {
    let (calendar, _) = lock(&state.db).calendar_or_default().map_err(err)?;
    Ok(calendar_dto(&calendar, Timestamp::now()))
}

#[derive(Debug, Serialize)]
pub struct ZoneDto {
    name: String,
    label: String,
}

/// Region time zones such as `Asia/Kolkata`, plus UTC, sorted by name.
/// Aliases kept for old systems (`posix/`, `right/`, `SystemV/`, `Etc/`)
/// are left out.
fn zone_names() -> Vec<String> {
    let skip = ["posix/", "right/", "SystemV/", "Etc/"];
    let mut names: Vec<String> = jiff::tz::db()
        .available()
        .map(|name| name.as_str().to_owned())
        .filter(|name| {
            (name.contains('/') && !skip.iter().any(|p| name.starts_with(p))) || name == "UTC"
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[tauri::command]
pub async fn time_zones() -> Vec<ZoneDto> {
    let now = Timestamp::now();
    zone_names()
        .into_iter()
        .filter_map(|name| {
            let config = CalendarConfig::new(&name, 0, jiff::civil::Weekday::Monday).ok()?;
            Some(ZoneDto {
                label: config.zone_label(now),
                name,
            })
        })
        .collect()
}

/// Changes the calendar. During the first-run setup it applies to all
/// time; afterwards from the start of next week, so past days never
/// regroup.
#[tauri::command]
pub async fn save_calendar(
    state: State<'_, AppState>,
    time_zone: String,
    day_start_minutes: u16,
    week_start: i64,
) -> Result<CalendarDto, String> {
    let config = CalendarConfig::new(
        &time_zone,
        day_start_minutes,
        weekday_from_offset(week_start).map_err(err)?,
    )
    .map_err(err)?;
    let now = Timestamp::now();
    let mut db = lock(&state.db);
    let calendar = if settings::onboarded(&db).map_err(err)? {
        let (mut calendar, _) = db.calendar_or_default().map_err(err)?;
        calendar.schedule_change(now, config);
        calendar
    } else {
        Calendar::new(config)
    };
    db.save_calendar(&calendar).map_err(err)?;
    Ok(calendar_dto(&calendar, now))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionDto {
    id: &'static str,
    status: &'static str,
}

fn dto(permission: &dyn Permission) -> PermissionDto {
    PermissionDto {
        id: permission.id().as_str(),
        status: permission.status().as_str(),
    }
}

/// Runs `f` with one permission on a blocking thread: checks run D-Bus
/// calls and `gsettings`, and on macOS wait for system prompts.
async fn with_permission<T: Send + 'static>(
    app: AppHandle,
    id: PermissionId,
    f: impl FnOnce(&dyn Permission) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let permission = state
            .permissions
            .iter()
            .find(|p| p.id() == id)
            .ok_or_else(|| format!("{} is not needed on this system", id.as_str()))?;
        f(permission.as_ref())
    })
    .await
    .map_err(err)?
}

/// Every permission with its live status. Those that only window titles
/// need are left out while title recording is off.
#[tauri::command]
pub async fn permissions(app: AppHandle) -> Result<Vec<PermissionDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let titles = Settings::load(&lock(&state.db)).is_ok_and(|s| s.tracker.record_titles);
        state
            .permissions
            .iter()
            .filter(|p| titles || !p.only_with_titles())
            .map(|p| dto(p.as_ref()))
            .collect()
    })
    .await
    .map_err(err)
}

#[tauri::command]
pub async fn grant_permission(app: AppHandle, id: String) -> Result<PermissionDto, String> {
    let id = PermissionId::parse(&id).ok_or_else(|| format!("unknown permission {id:?}"))?;
    with_permission(app, id, |permission| {
        let status = permission.request().map_err(err)?;
        log_info!(
            "Permission {} is now {}.",
            permission.id().as_str(),
            status.as_str()
        );
        Ok(PermissionDto {
            id: permission.id().as_str(),
            status: status.as_str(),
        })
    })
    .await
}

/// Settings > General > Start at login.
#[tauri::command]
pub async fn set_start_at_login(app: AppHandle, enabled: bool) -> Result<PermissionDto, String> {
    with_permission(app, PermissionId::Autostart, move |permission| {
        if enabled {
            permission.request().map_err(err)?;
        } else {
            permission.revoke().map_err(err)?;
        }
        Ok(dto(permission))
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingDto {
    done: bool,
    /// Without a tray, closing the window minimizes it instead.
    has_tray: bool,
}

#[tauri::command]
pub async fn onboarding_status(state: State<'_, AppState>) -> Result<OnboardingDto, String> {
    Ok(OnboardingDto {
        done: settings::onboarded(&lock(&state.db)).map_err(err)?,
        has_tray: state.has_tray,
    })
}

#[tauri::command]
pub async fn finish_onboarding(state: State<'_, AppState>) -> Result<(), String> {
    settings::set_onboarded(&lock(&state.db)).map_err(err)?;
    log_info!("First-run setup finished.");
    Ok(())
}

/// Asks where to save, with `default_name` filled in. `None` when the user
/// cancels.
async fn ask_save_path(
    app: &AppHandle,
    title: &str,
    filter: (&str, &str),
    default_name: String,
) -> Result<Option<PathBuf>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(filter.0, &[filter.1])
        .set_file_name(default_name);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        dialog = dialog.set_parent(&window);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(err)?;
    picked.map(|p| p.into_path().map_err(err)).transpose()
}

/// Writes a file only its owner can read: exports hold usage history.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

/// Exports every span as `csv` or `json`. Returns where it was saved, or
/// `None` when the user cancelled.
#[tauri::command]
pub async fn export_data(app: AppHandle, format: String) -> Result<Option<String>, String> {
    let format = Format::parse(&format).ok_or_else(|| format!("unknown format {format:?}"))?;
    let today = {
        let state = app.state::<AppState>();
        let (calendar, _) = lock(&state.db).calendar_or_default().map_err(err)?;
        calendar.day_of(Timestamp::now())
    };
    let name = format!("pc-wellbeing-{today}.{}", format.extension());
    let filter = match format {
        Format::Csv => ("CSV", "csv"),
        Format::Json => ("JSON", "json"),
    };
    let Some(path) = ask_save_path(&app, text::EXPORT_TITLE, filter, name).await? else {
        return Ok(None);
    };
    let bytes = {
        let state = app.state::<AppState>();
        let mut db = lock(&state.db);
        let (calendar, _) = db.calendar_or_default().map_err(err)?;
        let mut guess = lock(&state.guess);
        export::render(&db, &calendar, guess.as_mut(), format, Timestamp::now()).map_err(err)?
    };
    write_private(&path, &bytes).map_err(err)?;
    log_info!("Data exported as {}.", format.extension());
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn export_logs(app: AppHandle) -> Result<Option<String>, String> {
    let name = format!(
        "pc-wellbeing-logs-{}.txt",
        Timestamp::now().strftime("%Y-%m-%d")
    );
    let Some(path) = ask_save_path(&app, text::EXPORT_LOGS_TITLE, ("Text", "txt"), name).await?
    else {
        return Ok(None);
    };
    let bytes = logging::contents().map_err(err)?;
    write_private(&path, &bytes).map_err(err)?;
    Ok(Some(path.display().to_string()))
}

/// Erases all history; with `reset_settings` also settings, the calendar,
/// categories and the Don't track list. Logs are emptied too.
#[tauri::command]
pub async fn delete_all_data(app: AppHandle, reset_settings: bool) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.state::<TrackerHandle>().delete_all(reset_settings)
    })
    .await
    .map_err(err)??;
    logging::clear().map_err(err)?;
    log_info!("All data deleted (settings reset: {reset_settings}).");
    if reset_settings {
        apply_theme(&app, Theme::System);
    }
    Ok(())
}

#[tauri::command]
pub fn request_quit(app: AppHandle) {
    crate::tray::confirm_quit(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_convert_both_ways() {
        let settings = Settings::default();
        let dto = SettingsDto::from(&settings);
        assert_eq!(dto.idle_mins, 5);
        assert_eq!(dto.break_interval_mins, 60);
        assert_eq!(dto.theme, "system");
        assert_eq!(Settings::try_from(dto.clone()).unwrap(), settings);
        let bad = SettingsDto {
            theme: "blue".into(),
            ..dto
        };
        assert!(Settings::try_from(bad).is_err());
    }

    #[test]
    fn zone_list_skips_aliases() {
        let names = zone_names();
        assert!(names.iter().any(|n| n == "Asia/Kolkata"));
        assert!(names.iter().any(|n| n == "UTC"));
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("posix/") || n.starts_with("Etc/"))
        );
    }

    #[test]
    fn pending_calendar_changes_are_reported() {
        let now: Timestamp = "2026-11-26T10:00:00Z".parse().unwrap();
        let config = |zone| CalendarConfig::new(zone, 240, jiff::civil::Weekday::Monday).unwrap();
        let mut calendar = Calendar::new(config("Asia/Kolkata"));
        let dto = calendar_dto(&calendar, now);
        assert!(dto.pending.is_none());
        assert_eq!(dto.current.zone_label, "Asia/Kolkata (GMT+05:30)");

        calendar.schedule_change(now, config("Europe/London"));
        let dto = calendar_dto(&calendar, now);
        assert_eq!(dto.current.time_zone, "Asia/Kolkata");
        let pending = dto.pending.unwrap();
        // Thursday 26 Nov: the change applies from Monday 30 Nov.
        assert_eq!(pending.effective_date, "2026-11-30");
        assert_eq!(pending.config.time_zone, "Europe/London");
    }
}
