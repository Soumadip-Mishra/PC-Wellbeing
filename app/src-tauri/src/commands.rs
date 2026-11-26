//! Commands the UI calls through `invoke`. Durations travel as whole
//! milliseconds and dates as `YYYY-MM-DD` strings.

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use pcw_core::calendar::Calendar;
use pcw_core::categories::{Category, Guess};
use pcw_core::model::AppId;
use pcw_core::report::{
    self, AppDetail, AppEntry, BackgroundEntry, CategorySummary, DayReport, WeekReport,
};
use pcw_core::storage::{self, Storage};
use serde::Serialize;
use tauri::State;

use crate::AppState;
use crate::tracking::{TrackerHandle, TrackerStatus};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRow {
    app_id: String,
    name: String,
    ms: i64,
    kind: AppKind,
    category: &'static str,
}

/// How the UI draws a row: System and Unknown app have no icon or details.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AppKind {
    App,
    System,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundRow {
    app_id: String,
    name: String,
    ms: i64,
    reasons: Vec<&'static str>,
    category: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayReportDto {
    date: String,
    today: String,
    first_day: Option<String>,
    foreground_total_ms: i64,
    comparison_ms: i64,
    foreground: Vec<AppRow>,
    background: Vec<BackgroundRow>,
}

fn ms(duration: SignedDuration) -> i64 {
    duration.as_millis() as i64
}

impl From<AppEntry> for AppRow {
    fn from(entry: AppEntry) -> Self {
        Self {
            kind: kind_of(&entry.app_id),
            app_id: entry.app_id.to_string(),
            name: entry.name,
            ms: ms(entry.duration),
            category: entry.category.as_str(),
        }
    }
}

impl From<BackgroundEntry> for BackgroundRow {
    fn from(entry: BackgroundEntry) -> Self {
        Self {
            app_id: entry.app_id.to_string(),
            name: entry.name,
            ms: ms(entry.duration),
            reasons: entry.reasons.iter().map(|r| r.as_str()).collect(),
            category: entry.category.as_str(),
        }
    }
}

impl From<DayReport> for DayReportDto {
    fn from(report: DayReport) -> Self {
        Self {
            date: report.date.to_string(),
            today: report.today.to_string(),
            first_day: report.first_day.map(|d| d.to_string()),
            foreground_total_ms: ms(report.foreground_total),
            comparison_ms: ms(report.comparison),
            foreground: report.foreground.into_iter().map(AppRow::from).collect(),
            background: report
                .background
                .into_iter()
                .map(BackgroundRow::from)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourDto {
    hour: i8,
    foreground_ms: i64,
    background_ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTotalDto {
    date: String,
    ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppDetailDto {
    app_id: String,
    name: String,
    kind: AppKind,
    category: &'static str,
    user_set: bool,
    excluded: bool,
    date: String,
    today: String,
    first_day: Option<String>,
    foreground_ms: i64,
    background_ms: i64,
    sessions: usize,
    longest_session_ms: i64,
    hours: Vec<HourDto>,
    days: Vec<DayTotalDto>,
    daily_average_ms: i64,
}

impl From<AppDetail> for AppDetailDto {
    fn from(d: AppDetail) -> Self {
        Self {
            kind: kind_of(&d.app_id),
            app_id: d.app_id.to_string(),
            name: d.name,
            category: d.assigned.category.as_str(),
            user_set: d.assigned.user_set,
            excluded: d.excluded,
            date: d.date.to_string(),
            today: d.today.to_string(),
            first_day: d.first_day.map(|d| d.to_string()),
            foreground_ms: ms(d.foreground),
            background_ms: ms(d.background),
            sessions: d.sessions,
            longest_session_ms: ms(d.longest_session),
            hours: d
                .hours
                .into_iter()
                .map(|h| HourDto {
                    hour: h.hour,
                    foreground_ms: ms(h.foreground),
                    background_ms: ms(h.background),
                })
                .collect(),
            days: d
                .days
                .into_iter()
                .map(|(date, total)| DayTotalDto {
                    date: date.to_string(),
                    ms: ms(total),
                })
                .collect(),
            daily_average_ms: ms(d.daily_average),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryTimeDto {
    category: &'static str,
    ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekDayDto {
    date: String,
    total_ms: i64,
    categories: Vec<CategoryTimeDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekReportDto {
    start_date: String,
    today: String,
    first_day: Option<String>,
    total_ms: i64,
    daily_average_ms: i64,
    comparison_ms: i64,
    days: Vec<WeekDayDto>,
    top_apps: Vec<AppRow>,
    most_active_day: Option<String>,
    peak_hour: Option<i8>,
    background: Vec<BackgroundRow>,
}

impl From<WeekReport> for WeekReportDto {
    fn from(w: WeekReport) -> Self {
        Self {
            start_date: w.start_date.to_string(),
            today: w.today.to_string(),
            first_day: w.first_day.map(|d| d.to_string()),
            total_ms: ms(w.total),
            daily_average_ms: ms(w.daily_average),
            comparison_ms: ms(w.comparison),
            days: w
                .days
                .into_iter()
                .map(|day| WeekDayDto {
                    date: day.date.to_string(),
                    total_ms: ms(day.total),
                    categories: day
                        .categories
                        .into_iter()
                        .map(|(category, total)| CategoryTimeDto {
                            category: category.as_str(),
                            ms: ms(total),
                        })
                        .collect(),
                })
                .collect(),
            top_apps: w.top_apps.into_iter().map(AppRow::from).collect(),
            most_active_day: w.most_active_day.map(|d| d.to_string()),
            peak_hour: w.peak_hour,
            background: w.background.into_iter().map(BackgroundRow::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryAppDto {
    app_id: String,
    name: String,
    kind: AppKind,
    user_set: bool,
    week_ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummaryDto {
    category: &'static str,
    today_ms: i64,
    week_ms: i64,
    apps: Vec<CategoryAppDto>,
}

impl From<CategorySummary> for CategorySummaryDto {
    fn from(s: CategorySummary) -> Self {
        Self {
            category: s.category.as_str(),
            today_ms: ms(s.today),
            week_ms: ms(s.week),
            apps: s
                .apps
                .into_iter()
                .map(|app| CategoryAppDto {
                    kind: kind_of(&app.app_id),
                    app_id: app.app_id.to_string(),
                    name: app.name,
                    user_set: app.user_set,
                    week_ms: ms(app.week),
                })
                .collect(),
        }
    }
}

fn kind_of(app_id: &AppId) -> AppKind {
    match app_id.as_str() {
        AppId::SYSTEM => AppKind::System,
        AppId::UNKNOWN => AppKind::Unknown,
        _ => AppKind::App,
    }
}

fn parse_date(date: Option<String>) -> Result<Option<Date>, String> {
    date.map(|d| {
        d.parse::<Date>()
            .map_err(|_| format!("invalid date {d:?}, expected YYYY-MM-DD"))
    })
    .transpose()
}

/// An app the user can categorize or exclude: not System or Unknown app.
fn user_app(app_id: String) -> Result<AppId, String> {
    let app_id = AppId::new(app_id);
    if app_id.as_str().is_empty() || kind_of(&app_id) != AppKind::App {
        return Err(format!("{app_id:?} cannot be changed"));
    }
    Ok(app_id)
}

/// Runs `f` with the database, the current calendar and the guesser.
fn with_reports<T>(
    state: &AppState,
    f: impl FnOnce(&Storage, &Calendar, &mut dyn Guess) -> storage::Result<T>,
) -> Result<T, String> {
    let mut db = crate::lock(&state.db);
    let (calendar, _) = db.calendar_or_default().map_err(|e| e.to_string())?;
    let mut guess = crate::lock(&state.guess);
    f(&db, &calendar, guess.as_mut()).map_err(|e| e.to_string())
}

/// Foreground and background time for `date` (`YYYY-MM-DD`), or for today
/// when `date` is missing.
#[tauri::command]
pub async fn day_report(
    state: State<'_, AppState>,
    date: Option<String>,
) -> Result<DayReportDto, String> {
    let date = parse_date(date)?;
    with_reports(&state, |db, calendar, guess| {
        report::day_report(db, calendar, guess, date, Timestamp::now())
    })
    .map(DayReportDto::from)
}

/// One app's day: totals, sessions, hours and the 7 days up to `date`.
#[tauri::command]
pub async fn app_detail(
    state: State<'_, AppState>,
    app_id: String,
    date: Option<String>,
) -> Result<AppDetailDto, String> {
    let date = parse_date(date)?;
    let app_id = AppId::new(app_id);
    with_reports(&state, |db, calendar, guess| {
        report::app_detail(db, calendar, guess, &app_id, date, Timestamp::now())
    })
    .map(AppDetailDto::from)
}

/// The week containing `date`, or this week when `date` is missing.
#[tauri::command]
pub async fn week_report(
    state: State<'_, AppState>,
    date: Option<String>,
) -> Result<WeekReportDto, String> {
    let date = parse_date(date)?;
    with_reports(&state, |db, calendar, guess| {
        report::week_report(db, calendar, guess, date, Timestamp::now())
    })
    .map(WeekReportDto::from)
}

/// All categories with today's and this week's totals and their apps.
#[tauri::command]
pub async fn categories_report(
    state: State<'_, AppState>,
) -> Result<Vec<CategorySummaryDto>, String> {
    with_reports(&state, |db, calendar, guess| {
        report::categories_report(db, calendar, guess, Timestamp::now())
    })
    .map(|rows| rows.into_iter().map(CategorySummaryDto::from).collect())
}

/// Moves an app to `category`, or back to its automatic guess when
/// `category` is missing.
#[tauri::command]
pub async fn set_app_category(
    state: State<'_, AppState>,
    app_id: String,
    category: Option<String>,
) -> Result<(), String> {
    let app_id = user_app(app_id)?;
    let category = category
        .map(|c| Category::parse(&c).ok_or_else(|| format!("unknown category {c:?}")))
        .transpose()?;
    crate::lock(&state.db)
        .set_app_category(&app_id, category)
        .map_err(|e| e.to_string())
}

/// "Don't track this app". The tracker picks the change up within 5 s;
/// recorded history is kept.
#[tauri::command]
pub async fn set_app_excluded(
    state: State<'_, AppState>,
    app_id: String,
    excluded: bool,
) -> Result<(), String> {
    let app_id = user_app(app_id)?;
    crate::lock(&state.db)
        .set_excluded(&app_id, excluded)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_status(tracker: State<'_, TrackerHandle>) -> TrackerStatus {
    tracker.status()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pcw_core::model::Reason;

    use super::*;

    #[test]
    fn converts_reports_for_the_ui() {
        let dto = DayReportDto::from(DayReport {
            date: date(2026, 11, 26),
            today: date(2026, 11, 26),
            first_day: None,
            foreground_total: SignedDuration::from_mins(90),
            comparison: SignedDuration::from_secs(1),
            foreground: vec![
                AppEntry {
                    app_id: AppId::new("firefox"),
                    name: "Firefox".into(),
                    category: Category::Browsing,
                    duration: SignedDuration::from_mins(60),
                },
                AppEntry {
                    app_id: AppId::system(),
                    name: "System".into(),
                    category: Category::Other,
                    duration: SignedDuration::from_mins(30),
                },
            ],
            background: vec![BackgroundEntry {
                app_id: AppId::new("music"),
                name: "Music".into(),
                category: Category::Entertainment,
                duration: SignedDuration::from_mins(5),
                reasons: vec![Reason::Audio, Reason::Cpu],
            }],
        });
        assert_eq!(dto.date, "2026-11-26");
        assert_eq!(dto.foreground_total_ms, 90 * 60_000);
        assert_eq!(dto.comparison_ms, 1000);
        assert_eq!(dto.foreground[0].kind, AppKind::App);
        assert_eq!(dto.foreground[0].category, "browsing");
        assert_eq!(dto.foreground[1].kind, AppKind::System);
        assert_eq!(dto.background[0].reasons, ["audio", "cpu"]);
        assert_eq!(dto.background[0].category, "entertainment");
        assert_eq!(kind_of(&AppId::unknown()), AppKind::Unknown);
    }

    #[test]
    fn only_real_apps_can_be_changed() {
        assert!(user_app("firefox".into()).is_ok());
        assert!(user_app("system".into()).is_err());
        assert!(user_app("unknown".into()).is_err());
        assert!(user_app(String::new()).is_err());
        assert_eq!(
            parse_date(Some("2026-11-26".into())),
            Ok(Some(date(2026, 11, 26)))
        );
        assert!(parse_date(Some("26/11/2026".into())).is_err());
    }
}
