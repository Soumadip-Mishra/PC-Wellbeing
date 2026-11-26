//! Ready-to-show summaries for the UI, built from stored spans.

use std::collections::HashMap;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::calendar::Calendar;
use crate::categories::{Assigned, Categorizer, Category, Guess};
use crate::model::{AppId, EventKind, Reason, Span};
use crate::storage::{Result, Storage};

/// Foreground spans of one app closer together than this count as one
/// session, so a quick look at another window does not split it.
pub const SESSION_GAP: SignedDuration = SignedDuration::from_secs(60);

/// How far back the Categories screen looks for apps with usage.
const KNOWN_APPS_WINDOW: SignedDuration = SignedDuration::from_hours(28 * 24);

/// How many apps the Week screen lists.
pub const WEEK_TOP_APPS: usize = 5;

/// One app row in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    pub app_id: AppId,
    pub name: String,
    pub category: Category,
    pub duration: SignedDuration,
}

/// One app row in the Background list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundEntry {
    pub app_id: AppId,
    pub name: String,
    pub category: Category,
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
    guess: &mut dyn Guess,
    date: Option<Date>,
    now: Timestamp,
) -> Result<DayReport> {
    let today = calendar.day_of(now);
    let date = date.unwrap_or(today);
    let day = calendar.day_range(date);
    let mut categories = Categorizer::new(db, guess)?;

    let foreground = foreground_entries(db, &mut categories, day.start, day.end)?;
    let background = background_entries(db, &mut categories, day.start, day.end)?;

    let comparison = match date.yesterday() {
        Ok(previous) if date <= today => {
            let prev = calendar.day_range(previous);
            let end = if date == today {
                same_point(prev.start, prev.end, now.duration_since(day.start))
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
        first_day: first_day(db, calendar)?,
        foreground_total: db.foreground_total(day.start, day.end)?,
        comparison,
        foreground,
        background,
    })
}

/// One hour of an app's day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HourUsage {
    pub start: Timestamp,
    /// The local clock hour, 0 to 23. A DST day repeats or skips one.
    pub hour: i8,
    pub foreground: SignedDuration,
    pub background: SignedDuration,
}

/// Everything the App detail screen shows for one app on one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppDetail {
    pub app_id: AppId,
    pub name: String,
    pub assigned: Assigned,
    pub excluded: bool,
    pub date: Date,
    pub today: Date,
    pub first_day: Option<Date>,
    pub foreground: SignedDuration,
    pub background: SignedDuration,
    /// Runs of foreground time, joining spans less than [`SESSION_GAP`]
    /// apart.
    pub sessions: usize,
    pub longest_session: SignedDuration,
    /// Every hour of the day, from the day start.
    pub hours: Vec<HourUsage>,
    /// Foreground time on the 7 days ending with `date`, oldest first.
    pub days: Vec<(Date, SignedDuration)>,
    /// The mean of `days`, counting only days from the first recorded day
    /// up to today.
    pub daily_average: SignedDuration,
}

/// Builds the App detail report for `app_id` on `date`, or today.
pub fn app_detail(
    db: &Storage,
    calendar: &Calendar,
    guess: &mut dyn Guess,
    app_id: &AppId,
    date: Option<Date>,
    now: Timestamp,
) -> Result<AppDetail> {
    let today = calendar.day_of(now);
    let date = date.unwrap_or(today);
    let day = calendar.day_range(date);
    let first_day = first_day(db, calendar)?;
    let spans = db.spans_of(app_id, day.start, day.end)?;

    let tz = calendar.config_at(day.start).tz();
    let buckets = HourBuckets::new(tz, day.start, day.end);
    let mut hours: Vec<HourUsage> = buckets
        .starts
        .iter()
        .map(|start| HourUsage {
            start: *start,
            hour: tz.to_datetime(*start).hour(),
            foreground: SignedDuration::ZERO,
            background: SignedDuration::ZERO,
        })
        .collect();
    for span in &spans {
        for (i, part) in buckets.split(span.start, span.end) {
            match span.kind {
                EventKind::Foreground => hours[i].foreground += part,
                EventKind::Background => hours[i].background += part,
            }
        }
    }
    let total = |kind| {
        hours
            .iter()
            .map(|h| match kind {
                EventKind::Foreground => h.foreground,
                EventKind::Background => h.background,
            })
            .sum::<SignedDuration>()
    };
    let (sessions, longest_session) = sessions(&spans, day.start, day.end);

    let mut days = Vec::with_capacity(7);
    for back in (0..7).rev() {
        let Some(d) = add_days(date, -back) else {
            continue;
        };
        let range = calendar.day_range(d);
        let fg: SignedDuration = db
            .spans_of(app_id, range.start, range.end)?
            .iter()
            .filter(|s| s.kind == EventKind::Foreground)
            .map(|s| overlap(s.start, s.end, range.start, range.end))
            .sum();
        days.push((d, fg));
    }
    let counted: Vec<SignedDuration> = days
        .iter()
        .filter(|(d, _)| *d <= today && first_day.is_some_and(|first| *d >= first))
        .map(|(_, ms)| *ms)
        .collect();

    Ok(AppDetail {
        name: display_name(db, app_id)?,
        assigned: Categorizer::new(db, guess)?.assigned(app_id),
        excluded: db.is_excluded(app_id)?,
        app_id: app_id.clone(),
        date,
        today,
        first_day,
        foreground: total(EventKind::Foreground),
        background: total(EventKind::Background),
        sessions,
        longest_session,
        hours,
        days,
        daily_average: average(&counted),
    })
}

/// One day of the Week screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekDay {
    pub date: Date,
    pub total: SignedDuration,
    /// Foreground time per category, in [`Category`] order, without zeros.
    pub categories: Vec<(Category, SignedDuration)>,
}

/// Everything the Week screen shows for one week.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekReport {
    pub start_date: Date,
    /// The day after the last day of the week.
    pub end_date: Date,
    pub today: Date,
    pub first_day: Option<Date>,
    pub total: SignedDuration,
    /// The total over the days from the first recorded day up to today.
    pub daily_average: SignedDuration,
    /// Last week's foreground time; for the current week only up to the
    /// same point in the week.
    pub comparison: SignedDuration,
    pub days: Vec<WeekDay>,
    /// The apps with the most foreground time, without System or Unknown.
    pub top_apps: Vec<AppEntry>,
    pub most_active_day: Option<Date>,
    /// The local clock hour, 0 to 23, with the most foreground time.
    pub peak_hour: Option<i8>,
    /// Background time per app over the week, largest first. Never summed.
    pub background: Vec<BackgroundEntry>,
}

/// Builds the report for the week that contains `date`, or this week.
pub fn week_report(
    db: &Storage,
    calendar: &Calendar,
    guess: &mut dyn Guess,
    date: Option<Date>,
    now: Timestamp,
) -> Result<WeekReport> {
    let today = calendar.day_of(now);
    let week = calendar.week_of(date.unwrap_or(today));
    let first_day = first_day(db, calendar)?;
    let mut categories = Categorizer::new(db, guess)?;

    let mut days = Vec::new();
    let mut day = week.start_date;
    while day < week.end_date {
        let range = calendar.day_range(day);
        let mut per_category: HashMap<Category, SignedDuration> = HashMap::new();
        let mut total = SignedDuration::ZERO;
        for usage in db.foreground_by_app(range.start, range.end)? {
            *per_category
                .entry(categories.category(&usage.app_id))
                .or_default() += usage.duration;
            total += usage.duration;
        }
        days.push(WeekDay {
            date: day,
            total,
            categories: Category::ALL
                .into_iter()
                .filter_map(|c| per_category.get(&c).map(|d| (c, *d)))
                .filter(|(_, d)| d.is_positive())
                .collect(),
        });
        let Some(next) = add_days(day, 1) else { break };
        day = next;
    }
    let total: SignedDuration = days.iter().map(|d| d.total).sum();

    let counted: Vec<SignedDuration> = days
        .iter()
        .filter(|d| d.date <= today && first_day.is_some_and(|first| d.date >= first))
        .map(|d| d.total)
        .collect();
    let daily_average = if counted.is_empty() {
        SignedDuration::ZERO
    } else {
        total / counted.len() as i32
    };

    let comparison = match week.start_date.yesterday() {
        Ok(before) if week.start <= now => {
            let prev = calendar.week_of(before);
            let end = if now < week.end {
                same_point(prev.start, prev.end, now.duration_since(week.start))
            } else {
                prev.end
            };
            db.foreground_total(prev.start, end)?
        }
        _ => SignedDuration::ZERO,
    };

    let top_apps = foreground_entries(db, &mut categories, week.start, week.end)?
        .into_iter()
        .filter(|e| !e.app_id.is_system() && e.app_id.as_str() != AppId::UNKNOWN)
        .take(WEEK_TOP_APPS)
        .collect();

    // Strictly greater keeps the earliest day or hour on a tie.
    let most_active_day = days
        .iter()
        .filter(|d| d.total.is_positive())
        .fold(None::<&WeekDay>, |best, d| match best {
            Some(b) if b.total >= d.total => Some(b),
            _ => Some(d),
        })
        .map(|d| d.date);

    let mut by_hour = [SignedDuration::ZERO; 24];
    let spans: Vec<Span> = db
        .spans(week.start, week.end)?
        .into_iter()
        .filter(|s| s.kind == EventKind::Foreground)
        .collect();
    let tz = calendar.config_at(week.start).tz();
    let buckets = HourBuckets::new(tz, week.start, week.end);
    let hour_of: Vec<usize> = buckets
        .starts
        .iter()
        .map(|s| tz.to_datetime(*s).hour() as usize)
        .collect();
    for span in &spans {
        for (i, part) in buckets.split(span.start, span.end) {
            by_hour[hour_of[i]] += part;
        }
    }
    let peak_hour = (0..24)
        .filter(|h| by_hour[*h].is_positive())
        .fold(None::<usize>, |best, h| match best {
            Some(b) if by_hour[b] >= by_hour[h] => Some(b),
            _ => Some(h),
        })
        .map(|h| h as i8);

    Ok(WeekReport {
        start_date: week.start_date,
        end_date: week.end_date,
        today,
        first_day,
        total,
        daily_average,
        comparison,
        days,
        top_apps,
        most_active_day,
        peak_hour,
        background: background_entries(db, &mut categories, week.start, week.end)?,
    })
}

/// One app on the Categories screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryApp {
    pub app_id: AppId,
    pub name: String,
    pub user_set: bool,
    /// Foreground time this week.
    pub week: SignedDuration,
}

/// One category on the Categories screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategorySummary {
    pub category: Category,
    pub today: SignedDuration,
    pub week: SignedDuration,
    /// Most used this week first, then by name.
    pub apps: Vec<CategoryApp>,
}

/// All seven categories, in [`Category`] order, with today's and this
/// week's foreground time. System and Unknown app count toward Other, so
/// the totals add up to the screen time shown elsewhere.
pub fn categories_report(
    db: &Storage,
    calendar: &Calendar,
    guess: &mut dyn Guess,
    now: Timestamp,
) -> Result<Vec<CategorySummary>> {
    let today = calendar.day_range(calendar.day_of(now));
    let week = calendar.week_of(today.date);
    let mut categories = Categorizer::new(db, guess)?;

    let today_by_app: HashMap<AppId, SignedDuration> = db
        .foreground_by_app(today.start, today.end)?
        .into_iter()
        .map(|u| (u.app_id, u.duration))
        .collect();
    let week_by_app: HashMap<AppId, SignedDuration> = db
        .foreground_by_app(week.start, week.end)?
        .into_iter()
        .map(|u| (u.app_id, u.duration))
        .collect();

    let mut summaries: Vec<CategorySummary> = Category::ALL
        .into_iter()
        .map(|category| CategorySummary {
            category,
            today: SignedDuration::ZERO,
            week: SignedDuration::ZERO,
            apps: Vec::new(),
        })
        .collect();
    let since = now.checked_sub(KNOWN_APPS_WINDOW).unwrap_or(Timestamp::MIN);
    let mut apps = db.known_apps(since)?;
    for app in week_by_app.keys() {
        if !apps.contains(app) {
            apps.push(app.clone());
        }
    }
    for app_id in apps {
        let assigned = categories.assigned(&app_id);
        let summary = &mut summaries[assigned.category as usize];
        let week = week_by_app.get(&app_id).copied().unwrap_or_default();
        summary.today += today_by_app.get(&app_id).copied().unwrap_or_default();
        summary.week += week;
        summary.apps.push(CategoryApp {
            name: display_name(db, &app_id)?,
            app_id,
            user_set: assigned.user_set,
            week,
        });
    }
    for summary in &mut summaries {
        summary
            .apps
            .sort_by(|a, b| b.week.cmp(&a.week).then_with(|| a.name.cmp(&b.name)));
    }
    Ok(summaries)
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

fn first_day(db: &Storage, calendar: &Calendar) -> Result<Option<Date>> {
    Ok(db.earliest_start()?.map(|ts| calendar.day_of(ts)))
}

/// Foreground rows for `[start, end)`, largest first with System last.
fn foreground_entries(
    db: &Storage,
    categories: &mut Categorizer<'_>,
    start: Timestamp,
    end: Timestamp,
) -> Result<Vec<AppEntry>> {
    let mut rows = db
        .foreground_by_app(start, end)?
        .into_iter()
        .map(|usage| {
            Ok(AppEntry {
                name: display_name(db, &usage.app_id)?,
                category: categories.category(&usage.app_id),
                app_id: usage.app_id,
                duration: usage.duration,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // A stable sort keeps the rest largest first.
    rows.sort_by_key(|entry| entry.app_id.is_system());
    Ok(rows)
}

fn background_entries(
    db: &Storage,
    categories: &mut Categorizer<'_>,
    start: Timestamp,
    end: Timestamp,
) -> Result<Vec<BackgroundEntry>> {
    db.background_by_app(start, end)?
        .into_iter()
        .map(|usage| {
            Ok(BackgroundEntry {
                name: display_name(db, &usage.app_id)?,
                category: categories.category(&usage.app_id),
                app_id: usage.app_id,
                duration: usage.duration,
                reasons: usage.reasons,
            })
        })
        .collect()
}

/// The point `elapsed` into `[start, end)`, so a period still in progress
/// is compared with the same stretch of the one before.
fn same_point(start: Timestamp, end: Timestamp, elapsed: SignedDuration) -> Timestamp {
    let elapsed = elapsed.max(SignedDuration::ZERO);
    end.min(start.checked_add(elapsed).unwrap_or(end))
}

fn add_days(date: Date, days: i64) -> Option<Date> {
    date.checked_add(jiff::Span::new().days(days)).ok()
}

fn overlap(a0: Timestamp, a1: Timestamp, b0: Timestamp, b1: Timestamp) -> SignedDuration {
    a1.min(b1)
        .duration_since(a0.max(b0))
        .max(SignedDuration::ZERO)
}

fn average(values: &[SignedDuration]) -> SignedDuration {
    if values.is_empty() {
        return SignedDuration::ZERO;
    }
    values.iter().copied().sum::<SignedDuration>() / values.len() as i32
}

/// Number of sessions and the longest one among the foreground `spans`,
/// clipped to `[start, end)`. Spans less than [`SESSION_GAP`] apart join.
fn sessions(spans: &[Span], start: Timestamp, end: Timestamp) -> (usize, SignedDuration) {
    let mut runs: Vec<(Timestamp, Timestamp)> = Vec::new();
    let mut clipped: Vec<(Timestamp, Timestamp)> = spans
        .iter()
        .filter(|s| s.kind == EventKind::Foreground)
        .map(|s| (s.start.max(start), s.end.min(end)))
        .filter(|(s, e)| s < e)
        .collect();
    clipped.sort();
    for (s, e) in clipped {
        match runs.last_mut() {
            Some(last) if s.duration_since(last.1) < SESSION_GAP => last.1 = last.1.max(e),
            _ => runs.push((s, e)),
        }
    }
    let longest = runs
        .iter()
        .map(|(s, e)| e.duration_since(*s))
        .max()
        .unwrap_or_default();
    (runs.len(), longest)
}

/// `[start, end)` cut at every local top of the hour.
struct HourBuckets {
    starts: Vec<Timestamp>,
    end: Timestamp,
}

impl HourBuckets {
    fn new(tz: &TimeZone, start: Timestamp, end: Timestamp) -> Self {
        let hour = SignedDuration::from_hours(1);
        let mut starts = Vec::new();
        let mut at = start;
        while at < end {
            starts.push(at);
            // Step back to this local hour's start in absolute time, then a
            // whole hour on. Every zone's offset is a multiple of 15 minutes,
            // so this lands on the next local top of the hour, also across
            // DST changes.
            let local = tz.to_datetime(at);
            let into = SignedDuration::from_secs(
                i64::from(local.minute()) * 60 + i64::from(local.second()),
            ) + SignedDuration::from_nanos(i64::from(local.subsec_nanosecond()));
            let next = at - into + hour;
            at = if next > at { next } else { at + hour };
        }
        Self { starts, end }
    }

    /// The parts of `[start, end)` inside each bucket, as `(index, length)`.
    fn split(
        &self,
        start: Timestamp,
        end: Timestamp,
    ) -> impl Iterator<Item = (usize, SignedDuration)> + '_ {
        let first = self
            .starts
            .partition_point(|b| *b <= start)
            .saturating_sub(1);
        (first..self.starts.len())
            .take_while(move |i| self.starts[*i] < end)
            .map(move |i| {
                let bucket_end = self.starts.get(i + 1).copied().unwrap_or(self.end);
                (i, overlap(start, end, self.starts[i], bucket_end))
            })
            .filter(|(_, part)| part.is_positive())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::calendar::CalendarConfig;
    use crate::sessionizer::{SpanKey, SpanOp};

    fn calendar() -> Calendar {
        Calendar::new(CalendarConfig::new("Asia/Kolkata", 240, Weekday::Monday).unwrap())
    }

    /// 2026-11-`day` at `h:m` in Kolkata.
    fn at(day: i8, h: i8, m: i8) -> Timestamp {
        TimeZone::get("Asia/Kolkata")
            .unwrap()
            .to_timestamp(date(2026, 11, day).at(h, m, 0, 0))
            .unwrap()
    }

    fn mins(m: i64) -> SignedDuration {
        SignedDuration::from_mins(m)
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

    /// Guesses from a fixed table, Other for anything else.
    struct Table(Vec<(&'static str, Category)>);

    impl Guess for Table {
        fn guess(&mut self, app_id: &AppId) -> Category {
            self.0
                .iter()
                .find(|(id, _)| *id == app_id.as_str())
                .map_or(Category::Other, |(_, c)| *c)
        }
    }

    fn guess() -> Table {
        Table(vec![
            ("firefox", Category::Browsing),
            ("code", Category::Productive),
            ("music", Category::Entertainment),
        ])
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
        let report = day_report(&db, &calendar(), &mut guess(), None, at(26, 12, 0)).unwrap();
        assert_eq!(report.date, date(2026, 11, 26));
        assert_eq!(report.today, report.date);
        assert_eq!(report.first_day, Some(date(2026, 11, 25)));
        assert_eq!(report.foreground_total, mins(110));
        assert_eq!(report.comparison, SignedDuration::from_hours(1));
        let rows: Vec<(&str, &str, Category, i64)> = report
            .foreground
            .iter()
            .map(|e| {
                (
                    e.app_id.as_str(),
                    e.name.as_str(),
                    e.category,
                    e.duration.as_mins(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("firefox", "Firefox", Category::Browsing, 30),
                ("code", "code", Category::Productive, 20),
                ("system", "System", Category::Other, 60),
            ]
        );
        assert_eq!(report.background.len(), 1);
        assert_eq!(report.background[0].duration, mins(45));
        assert_eq!(report.background[0].category, Category::Entertainment);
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
        let report = day_report(
            &db,
            &calendar(),
            &mut guess(),
            Some(date(2026, 11, 25)),
            at(26, 12, 0),
        )
        .unwrap();
        // 22:00 to 01:00 belongs to the 24th: the day starts at 4:00 AM.
        assert_eq!(report.comparison, SignedDuration::from_hours(3));
        assert_eq!(report.foreground_total, SignedDuration::from_hours(1));
        assert_eq!(report.first_day, Some(date(2026, 11, 24)));

        let empty = day_report(
            &Storage::open_in_memory().unwrap(),
            &calendar(),
            &mut guess(),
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

    #[test]
    fn app_detail_has_sessions_hours_and_seven_days() {
        let mut db = Storage::open_in_memory().unwrap();
        let firefox = AppId::new("firefox");
        db.remember_app_name(&firefox, "Firefox").unwrap();
        db.set_app_category(&firefox, Some(Category::Productive))
            .unwrap();
        db.set_excluded(&firefox, true).unwrap();
        use EventKind::{Background, Foreground};
        store(
            &mut db,
            &[
                ("firefox", Foreground, at(25, 9, 0), at(25, 10, 0)),
                // A 30 s gap joins these two into one 50 min session.
                ("firefox", Foreground, at(26, 9, 0), at(26, 9, 30)),
                (
                    "firefox",
                    Foreground,
                    at(26, 9, 30) + SignedDuration::from_secs(30),
                    at(26, 9, 50),
                ),
                ("firefox", Foreground, at(26, 11, 0), at(26, 11, 10)),
                ("firefox", Background, at(26, 10, 15), at(26, 10, 45)),
                ("code", Foreground, at(26, 10, 0), at(26, 10, 15)),
            ],
        );
        let d = app_detail(
            &db,
            &calendar(),
            &mut guess(),
            &firefox,
            None,
            at(26, 12, 0),
        )
        .unwrap();
        assert_eq!(d.name, "Firefox");
        assert_eq!(
            d.assigned,
            Assigned {
                category: Category::Productive,
                user_set: true
            }
        );
        assert!(d.excluded);
        assert_eq!(d.foreground, mins(60) - SignedDuration::from_secs(30));
        assert_eq!(d.background, mins(30));
        assert_eq!(d.sessions, 2);
        assert_eq!(d.longest_session, mins(50));

        assert_eq!(d.hours.len(), 24);
        assert_eq!(d.hours[0].hour, 4, "the day starts at 4 AM");
        assert_eq!(d.hours[23].hour, 3);
        let nine = &d.hours[5];
        assert_eq!(
            (nine.hour, nine.foreground),
            (9, mins(50) - SignedDuration::from_secs(30))
        );
        assert_eq!((d.hours[6].hour, d.hours[6].background), (10, mins(30)));

        assert_eq!(d.days.len(), 7);
        assert_eq!(d.days[0].0, date(2026, 11, 20));
        assert_eq!(d.days[5], (date(2026, 11, 25), mins(60)));
        assert_eq!(d.days[6].1, d.foreground);
        // Only the 25th and 26th count: nothing was recorded before.
        assert_eq!(
            d.daily_average,
            (mins(120) - SignedDuration::from_secs(30)) / 2
        );
    }

    #[test]
    fn hours_follow_local_clock_across_dst() {
        let london = TimeZone::get("Europe/London").unwrap();
        let cal =
            Calendar::new(CalendarConfig::new("Europe/London", 240, Weekday::Monday).unwrap());
        // Clocks go from 01:00 to 02:00 on 29 March 2026.
        let day = cal.day_range(date(2026, 3, 28));
        let buckets = HourBuckets::new(&london, day.start, day.end);
        let hours: Vec<i8> = buckets
            .starts
            .iter()
            .map(|s| london.to_datetime(*s).hour())
            .collect();
        let mut expected: Vec<i8> = (4..24).collect();
        expected.extend([0, 2, 3]);
        assert_eq!(hours, expected);

        // A half-hour offset still cuts at local tops of the hour.
        let kolkata = TimeZone::get("Asia/Kolkata").unwrap();
        let b = HourBuckets::new(&kolkata, at(26, 9, 20), at(26, 11, 0));
        assert_eq!(b.starts, [at(26, 9, 20), at(26, 10, 0)]);
        let parts: Vec<_> = b.split(at(26, 9, 50), at(26, 10, 5)).collect();
        assert_eq!(parts, [(0, mins(10)), (1, mins(5))]);
    }

    #[test]
    fn week_report_totals_average_and_peaks() {
        let mut db = Storage::open_in_memory().unwrap();
        use EventKind::{Background, Foreground};
        store(
            &mut db,
            &[
                // Last week: Monday 16th and Friday 20th.
                ("firefox", Foreground, at(16, 10, 0), at(16, 11, 0)),
                ("code", Foreground, at(20, 10, 0), at(20, 13, 0)),
                // This week, Monday 23rd to Thursday 26th (today).
                ("firefox", Foreground, at(23, 20, 0), at(23, 21, 0)),
                ("music", Background, at(24, 10, 0), at(24, 10, 20)),
                ("code", Foreground, at(25, 20, 0), at(25, 22, 0)),
                ("system", Foreground, at(26, 9, 0), at(26, 9, 30)),
                ("firefox", Foreground, at(26, 9, 30), at(26, 10, 0)),
            ],
        );
        let w = week_report(&db, &calendar(), &mut guess(), None, at(26, 12, 0)).unwrap();
        assert_eq!(w.start_date, date(2026, 11, 23));
        assert_eq!(w.end_date, date(2026, 11, 30));
        assert_eq!(w.total, mins(240));
        assert_eq!(w.daily_average, mins(60), "4 h over Monday to Thursday");
        assert_eq!(w.comparison, mins(60), "last week up to Thursday noon");
        assert_eq!(w.days.len(), 7);
        assert_eq!(w.days[0].categories, [(Category::Browsing, mins(60))]);
        assert!(
            w.days[1].categories.is_empty(),
            "background is not screen time"
        );
        assert_eq!(
            w.days[3].categories,
            [(Category::Browsing, mins(30)), (Category::Other, mins(30))]
        );
        let top: Vec<(&str, i64)> = w
            .top_apps
            .iter()
            .map(|e| (e.app_id.as_str(), e.duration.as_mins()))
            .collect();
        assert_eq!(top, [("code", 120), ("firefox", 90)]);
        assert_eq!(w.most_active_day, Some(date(2026, 11, 25)));
        assert_eq!(w.peak_hour, Some(20));
        assert_eq!(w.background.len(), 1);

        let last = week_report(
            &db,
            &calendar(),
            &mut guess(),
            Some(date(2026, 11, 18)),
            at(26, 12, 0),
        )
        .unwrap();
        assert_eq!(last.total, mins(240));
        assert_eq!(
            last.daily_average,
            mins(240) / 7,
            "a past week counts all 7 days"
        );
        assert_eq!(
            last.comparison,
            SignedDuration::ZERO,
            "nothing the week before"
        );
        assert_eq!(last.peak_hour, Some(10));
    }

    #[test]
    fn categories_add_up_and_list_known_apps() {
        let mut db = Storage::open_in_memory().unwrap();
        db.remember_app_name(&AppId::new("gedit"), "Text Editor")
            .unwrap();
        db.set_app_category(&AppId::new("music"), Some(Category::Productive))
            .unwrap();
        use EventKind::{Background, Foreground};
        store(
            &mut db,
            &[
                ("firefox", Foreground, at(23, 20, 0), at(23, 21, 0)),
                ("code", Foreground, at(25, 20, 0), at(25, 22, 0)),
                ("system", Foreground, at(26, 9, 0), at(26, 9, 30)),
                ("firefox", Foreground, at(26, 9, 30), at(26, 10, 0)),
                ("music", Background, at(26, 10, 0), at(26, 10, 30)),
            ],
        );
        let report = categories_report(&db, &calendar(), &mut guess(), at(26, 12, 0)).unwrap();
        assert_eq!(report.len(), 7);
        let row = |c: Category| report.iter().find(|s| s.category == c).unwrap();
        let browsing = row(Category::Browsing);
        assert_eq!((browsing.today, browsing.week), (mins(30), mins(90)));
        assert_eq!(browsing.apps[0].app_id.as_str(), "firefox");
        let productive = row(Category::Productive);
        assert_eq!((productive.today, productive.week), (mins(0), mins(120)));
        let names: Vec<(&str, bool)> = productive
            .apps
            .iter()
            .map(|a| (a.app_id.as_str(), a.user_set))
            .collect();
        assert_eq!(names, [("code", false), ("music", true)]);
        let other = row(Category::Other);
        assert_eq!((other.today, other.week), (mins(30), mins(30)));
        let other_apps: Vec<&str> = other.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(other_apps, ["System", "Text Editor"]);
        let week_total: SignedDuration = report.iter().map(|s| s.week).sum();
        assert_eq!(week_total, mins(240));
    }
}
