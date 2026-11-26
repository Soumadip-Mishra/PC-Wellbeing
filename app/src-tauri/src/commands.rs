//! Commands the UI calls through `invoke`. Durations travel as whole
//! milliseconds and dates as `YYYY-MM-DD` strings.

use jiff::Timestamp;
use jiff::civil::Date;
use pcw_core::model::AppId;
use pcw_core::report::{self, DayReport};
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

impl From<DayReport> for DayReportDto {
    fn from(report: DayReport) -> Self {
        Self {
            date: report.date.to_string(),
            today: report.today.to_string(),
            first_day: report.first_day.map(|d| d.to_string()),
            foreground_total_ms: report.foreground_total.as_millis() as i64,
            comparison_ms: report.comparison.as_millis() as i64,
            foreground: report
                .foreground
                .into_iter()
                .map(|entry| AppRow {
                    kind: kind_of(&entry.app_id),
                    app_id: entry.app_id.to_string(),
                    name: entry.name,
                    ms: entry.duration.as_millis() as i64,
                })
                .collect(),
            background: report
                .background
                .into_iter()
                .map(|entry| BackgroundRow {
                    app_id: entry.app_id.to_string(),
                    name: entry.name,
                    ms: entry.duration.as_millis() as i64,
                    reasons: entry.reasons.iter().map(|r| r.as_str()).collect(),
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

/// Foreground and background time for `date` (`YYYY-MM-DD`), or for today
/// when `date` is missing.
#[tauri::command]
pub async fn day_report(
    state: State<'_, AppState>,
    date: Option<String>,
) -> Result<DayReportDto, String> {
    let date = date
        .map(|d| {
            d.parse::<Date>()
                .map_err(|_| format!("invalid date {d:?}, expected YYYY-MM-DD"))
        })
        .transpose()?;
    let mut db = crate::lock(&state.db);
    let (calendar, _) = db.calendar_or_default().map_err(|e| e.to_string())?;
    report::day_report(&db, &calendar, date, Timestamp::now())
        .map(DayReportDto::from)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_status(tracker: State<'_, TrackerHandle>) -> TrackerStatus {
    tracker.status()
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use jiff::civil::date;
    use pcw_core::model::Reason;
    use pcw_core::report::{AppEntry, BackgroundEntry};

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
                    duration: SignedDuration::from_mins(60),
                },
                AppEntry {
                    app_id: AppId::system(),
                    name: "System".into(),
                    duration: SignedDuration::from_mins(30),
                },
            ],
            background: vec![BackgroundEntry {
                app_id: AppId::new("music"),
                name: "Music".into(),
                duration: SignedDuration::from_mins(5),
                reasons: vec![Reason::Audio, Reason::Cpu],
            }],
        });
        assert_eq!(dto.date, "2026-11-26");
        assert_eq!(dto.foreground_total_ms, 90 * 60_000);
        assert_eq!(dto.comparison_ms, 1000);
        assert_eq!(dto.foreground[0].kind, AppKind::App);
        assert_eq!(dto.foreground[1].kind, AppKind::System);
        assert_eq!(dto.background[0].reasons, ["audio", "cpu"]);
        assert_eq!(kind_of(&AppId::unknown()), AppKind::Unknown);
    }
}
