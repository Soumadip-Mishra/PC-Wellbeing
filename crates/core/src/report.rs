//! Ready-to-show summaries for the UI, built from stored spans.

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};

use crate::calendar::Calendar;
use crate::model::{AppId, Reason};
use crate::storage::{Result, Storage};

/// One app row in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    pub app_id: AppId,
    pub name: String,
    pub duration: SignedDuration,
}

/// One app row in the Background list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundEntry {
    pub app_id: AppId,
    pub name: String,
    pub duration: SignedDuration,
    /// Distinct reasons, in [`Reason`] order.
    pub reasons: Vec<Reason>,
}

/// Everything the Today screen shows for one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayReport {
    pub date: Date,
    /// The current day in the user's calendar.
    pub today: Date,
    /// The first day with any recorded usage, if any.
    pub first_day: Option<Date>,
    pub foreground_total: SignedDuration,
    /// Foreground time of the day before, for the change shown under the
    /// total. For today it covers the day before only up to the same point
    /// in the day, so a morning is not compared against a whole day.
    pub comparison: SignedDuration,
    /// Foreground time per app, largest first, with the System row last.
    pub foreground: Vec<AppEntry>,
    /// Background time per app, largest first. Never summed.
    pub background: Vec<BackgroundEntry>,
}

/// Builds the report for `date`, or for today when `date` is `None`.
pub fn day_report(
    db: &Storage,
    calendar: &Calendar,
    date: Option<Date>,
    now: Timestamp,
) -> Result<DayReport> {
    let today = calendar.day_of(now);
    let date = date.unwrap_or(today);
    let day = calendar.day_range(date);

    let mut foreground = db
        .foreground_by_app(day.start, day.end)?
        .into_iter()
        .map(|usage| {
            Ok(AppEntry {
                name: display_name(db, &usage.app_id)?,
                app_id: usage.app_id,
                duration: usage.duration,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // A stable sort keeps the rest largest first.
    foreground.sort_by_key(|entry| entry.app_id.is_system());

    let background = db
        .background_by_app(day.start, day.end)?
        .into_iter()
        .map(|usage| {
            Ok(BackgroundEntry {
                name: display_name(db, &usage.app_id)?,
                app_id: usage.app_id,
                duration: usage.duration,
                reasons: usage.reasons,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let comparison = match date.yesterday() {
        Ok(previous) if date <= today => {
            let prev = calendar.day_range(previous);
            let end = if date == today {
                let elapsed = now.duration_since(day.start).max(SignedDuration::ZERO);
                prev.end
                    .min(prev.start.checked_add(elapsed).unwrap_or(prev.end))
            } else {
                prev.end
            };
            db.foreground_total(prev.start, end)?
        }
        _ => SignedDuration::ZERO,
    };

    Ok(DayReport {
        date,
        today,
        first_day: db.earliest_start()?.map(|ts| calendar.day_of(ts)),
        foreground_total: db.foreground_total(day.start, day.end)?,
        comparison,
        foreground,
        background,
    })
}

/// The name shown for an app: the one the platform reported, or else its ID.
pub fn display_name(db: &Storage, app_id: &AppId) -> Result<String> {
    Ok(match app_id.as_str() {
        AppId::SYSTEM => "System".to_owned(),
        AppId::UNKNOWN => "Unknown app".to_owned(),
        _ => db
            .app_name(app_id)?
            .unwrap_or_else(|| app_id.as_str().to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::calendar::CalendarConfig;
    use crate::model::{EventKind, Span};
    use crate::sessionizer::{SpanKey, SpanOp};

    fn calendar() -> Calendar {
        Calendar::new(CalendarConfig::new("Asia/Kolkata", 240, Weekday::Monday).unwrap())
    }

    /// 2026-11-26 at `h:m` in Kolkata.
    fn at(day: i8, h: i8, m: i8) -> Timestamp {
        jiff::tz::TimeZone::get("Asia/Kolkata")
            .unwrap()
            .to_timestamp(date(2026, 11, day).at(h, m, 0, 0))
            .unwrap()
    }

    fn store(db: &mut Storage, spans: &[(&str, EventKind, Timestamp, Timestamp)]) {
        let mut ops = Vec::new();
        for (i, (app, kind, start, end)) in spans.iter().enumerate() {
            let key = SpanKey(i as u64);
            ops.push(SpanOp::Open {
                key,
                span: Span {
                    start: *start,
                    end: *start,
                    app_id: AppId::new(*app),
                    kind: *kind,
                    reason: (*kind == EventKind::Background).then_some(Reason::Audio),
                    title: None,
                },
            });
            ops.push(SpanOp::Close { key, end: *end });
        }
        db.apply(&ops).unwrap();
    }

    #[test]
    fn today_lists_apps_with_system_last_and_compares_same_time_yesterday() {
        let mut db = Storage::open_in_memory().unwrap();
        db.remember_app_name(&AppId::new("firefox"), "Firefox")
            .unwrap();
        use EventKind::{Background, Foreground};
        store(
            &mut db,
            &[
                // Yesterday: 1 h in the morning, 2 h in the evening.
                ("firefox", Foreground, at(25, 9, 0), at(25, 10, 0)),
                ("firefox", Foreground, at(25, 18, 0), at(25, 20, 0)),
                // Today.
                ("system", Foreground, at(26, 8, 0), at(26, 9, 0)),
                ("firefox", Foreground, at(26, 9, 0), at(26, 9, 30)),
                ("code", Foreground, at(26, 9, 30), at(26, 9, 50)),
                ("music", Background, at(26, 9, 0), at(26, 9, 45)),
            ],
        );
        let report = day_report(&db, &calendar(), None, at(26, 12, 0)).unwrap();
        assert_eq!(report.date, date(2026, 11, 26));
        assert_eq!(report.today, report.date);
        assert_eq!(report.first_day, Some(date(2026, 11, 25)));
        assert_eq!(report.foreground_total, SignedDuration::from_mins(110));
        assert_eq!(report.comparison, SignedDuration::from_hours(1));
        let rows: Vec<(&str, &str, i64)> = report
            .foreground
            .iter()
            .map(|e| (e.app_id.as_str(), e.name.as_str(), e.duration.as_mins()))
            .collect();
        assert_eq!(
            rows,
            [
                ("firefox", "Firefox", 30),
                ("code", "code", 20),
                ("system", "System", 60),
            ]
        );
        assert_eq!(report.background.len(), 1);
        assert_eq!(report.background[0].duration, SignedDuration::from_mins(45));
        assert_eq!(report.background[0].reasons, [Reason::Audio]);
    }

    #[test]
    fn past_days_compare_against_the_whole_day_before() {
        let mut db = Storage::open_in_memory().unwrap();
        use EventKind::Foreground;
        store(
            &mut db,
            &[
                ("firefox", Foreground, at(24, 22, 0), at(25, 1, 0)),
                ("firefox", Foreground, at(25, 9, 0), at(25, 10, 0)),
            ],
        );
        let report = day_report(&db, &calendar(), Some(date(2026, 11, 25)), at(26, 12, 0)).unwrap();
        // 22:00 to 01:00 belongs to the 24th: the day starts at 4:00 AM.
        assert_eq!(report.comparison, SignedDuration::from_hours(3));
        assert_eq!(report.foreground_total, SignedDuration::from_hours(1));
        assert_eq!(report.first_day, Some(date(2026, 11, 24)));

        let empty = day_report(
            &Storage::open_in_memory().unwrap(),
            &calendar(),
            None,
            at(26, 3, 0),
        )
        .unwrap();
        assert_eq!(
            empty.today,
            date(2026, 11, 25),
            "3 AM still belongs to the day before"
        );
        assert_eq!(empty.first_day, None);
        assert!(empty.foreground.is_empty() && empty.background.is_empty());
    }
}
