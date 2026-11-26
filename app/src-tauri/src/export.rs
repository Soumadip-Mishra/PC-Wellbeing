//! Export of all recorded spans as CSV or JSON, for Settings > Data.
//!
//! Times are written in the configured time zone with their offset, so a
//! spreadsheet shows local times and the instant stays exact. The `date`
//! column is the user's calendar day the span starts in.

use std::collections::HashMap;

use jiff::Timestamp;
use pcw_core::calendar::Calendar;
use pcw_core::categories::{Categorizer, Guess};
use pcw_core::model::{AppId, Span};
use pcw_core::report;
use pcw_core::storage::{Storage, StorageError};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

struct AppInfo {
    name: String,
    category: &'static str,
}

fn local(calendar: &Calendar, ts: Timestamp) -> String {
    ts.to_zoned_datetime(calendar.config_at(ts).tz().clone())
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonExport<'a> {
    format: &'static str,
    version: u32,
    exported_at: String,
    time_zone: &'a str,
    apps: Vec<JsonApp<'a>>,
    events: Vec<JsonEvent<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonApp<'a> {
    app_id: &'a str,
    name: &'a str,
    category: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonEvent<'a> {
    date: String,
    start: String,
    end: String,
    duration_seconds: i64,
    kind: &'static str,
    app_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
}

/// Every stored span in `format`.
pub fn render(
    db: &Storage,
    calendar: &Calendar,
    guess: &mut dyn Guess,
    format: Format,
    now: Timestamp,
) -> Result<Vec<u8>, StorageError> {
    let spans = db.spans(Timestamp::MIN, Timestamp::MAX)?;
    let mut categorizer = Categorizer::new(db, guess)?;
    let mut apps: HashMap<AppId, AppInfo> = HashMap::new();
    for span in &spans {
        if !apps.contains_key(&span.app_id) {
            let info = AppInfo {
                name: report::display_name(db, &span.app_id)?,
                category: categorizer.category(&span.app_id).as_str(),
            };
            apps.insert(span.app_id.clone(), info);
        }
    }
    Ok(match format {
        Format::Csv => csv(calendar, &spans, &apps).into_bytes(),
        Format::Json => {
            let mut app_list: Vec<JsonApp> = apps
                .iter()
                .map(|(id, info)| JsonApp {
                    app_id: id.as_str(),
                    name: &info.name,
                    category: info.category,
                })
                .collect();
            app_list.sort_by(|a, b| a.app_id.cmp(b.app_id));
            let export = JsonExport {
                format: "pc-wellbeing-export",
                version: 1,
                exported_at: local(calendar, now),
                time_zone: calendar.config_at(now).time_zone(),
                apps: app_list,
                events: spans.iter().map(|s| json_event(calendar, s)).collect(),
            };
            serde_json::to_vec_pretty(&export).expect("export data always serializes")
        }
    })
}

fn json_event<'a>(calendar: &Calendar, span: &'a Span) -> JsonEvent<'a> {
    JsonEvent {
        date: calendar.day_of(span.start).to_string(),
        start: local(calendar, span.start),
        end: local(calendar, span.end),
        duration_seconds: span.duration().as_secs(),
        kind: span.kind.as_str(),
        app_id: span.app_id.as_str(),
        reason: span.reason.map(|r| r.as_str()),
        title: span.title.as_deref(),
    }
}

const CSV_HEADER: &str =
    "date,start,end,duration_seconds,kind,app_id,app_name,category,reason,title\n";

fn csv(calendar: &Calendar, spans: &[Span], apps: &HashMap<AppId, AppInfo>) -> String {
    let mut out = String::from(CSV_HEADER);
    for span in spans {
        let info = &apps[&span.app_id];
        let fields = [
            calendar.day_of(span.start).to_string(),
            local(calendar, span.start),
            local(calendar, span.end),
            span.duration().as_secs().to_string(),
            span.kind.as_str().to_owned(),
            csv_text(span.app_id.as_str()),
            csv_text(&info.name),
            info.category.to_owned(),
            span.reason.map_or(String::new(), |r| r.as_str().to_owned()),
            span.title.as_deref().map_or(String::new(), csv_text),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

/// One text field: quoted when needed, and with a leading `'` when it
/// starts like a formula, so a spreadsheet never runs a window title.
fn csv_text(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use jiff::civil::Weekday;
    use pcw_core::calendar::CalendarConfig;
    use pcw_core::categories::{Category, TableGuess};
    use pcw_core::model::{EventKind, Reason};
    use pcw_core::sessionizer::{SpanKey, SpanOp};

    use super::*;

    fn fixture(title: Option<&str>) -> (Storage, Calendar, Timestamp) {
        let mut db = Storage::open_in_memory().unwrap();
        let start: Timestamp = "2026-11-25T22:00:00Z".parse().unwrap();
        let spans = [
            Span {
                start,
                end: start + SignedDuration::from_mins(30),
                app_id: AppId::new("firefox"),
                kind: EventKind::Foreground,
                reason: None,
                title: title.map(str::to_owned),
            },
            Span {
                start,
                end: start + SignedDuration::from_mins(5),
                app_id: AppId::new("music"),
                kind: EventKind::Background,
                reason: Some(Reason::Audio),
                title: None,
            },
        ];
        let ops: Vec<SpanOp> = spans
            .into_iter()
            .enumerate()
            .flat_map(|(i, span)| {
                let key = SpanKey(i as u64);
                let end = span.end;
                [SpanOp::Open { key, span }, SpanOp::Close { key, end }]
            })
            .collect();
        db.apply(&ops).unwrap();
        db.remember_app_name(&AppId::new("firefox"), "Firefox, the browser")
            .unwrap();
        db.set_app_category(&AppId::new("firefox"), Some(Category::Browsing))
            .unwrap();
        let calendar =
            Calendar::new(CalendarConfig::new("Asia/Kolkata", 240, Weekday::Monday).unwrap());
        (db, calendar, start + SignedDuration::from_hours(1))
    }

    #[test]
    fn csv_has_local_times_and_quoted_fields() {
        let (db, calendar, now) = fixture(Some("=cmd|' /C calc'!A0"));
        let bytes = render(&db, &calendar, &mut TableGuess, Format::Csv, now).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], CSV_HEADER.trim_end());
        // 22:00 UTC is 03:30 in Kolkata, before the 4 AM day start, so the
        // span belongs to the 25th.
        assert_eq!(
            lines[1],
            "2026-11-25,2026-11-26T03:30:00+05:30,2026-11-26T04:00:00+05:30,1800,foreground,firefox,\"Firefox, the browser\",browsing,,'=cmd|' /C calc'!A0"
        );
        assert!(lines[2].starts_with("2026-11-25,"));
        assert!(lines[2].ends_with(",background,music,music,other,audio,"));
    }

    #[test]
    fn json_omits_missing_titles() {
        let (db, calendar, now) = fixture(None);
        let bytes = render(&db, &calendar, &mut TableGuess, Format::Json, now).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["format"], "pc-wellbeing-export");
        assert_eq!(value["timeZone"], "Asia/Kolkata");
        assert_eq!(value["events"].as_array().unwrap().len(), 2);
        assert_eq!(value["events"][0]["durationSeconds"], 1800);
        assert!(value["events"][0].get("title").is_none());
        assert_eq!(value["events"][1]["reason"], "audio");
        assert_eq!(value["apps"][0]["name"], "Firefox, the browser");
        assert!(!String::from_utf8(bytes).unwrap().contains("title"));
    }

    #[test]
    fn csv_text_escapes() {
        assert_eq!(csv_text("plain"), "plain");
        assert_eq!(csv_text("a \"b\""), "\"a \"\"b\"\"\"");
        assert_eq!(csv_text("-1"), "'-1");
        assert_eq!(csv_text("x\ny"), "\"x\ny\"");
    }
}
