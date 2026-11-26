//! Grouping UTC timestamps into the user's days and weeks.
//!
//! A day runs from the configured day start (4:00 AM by default) to the next
//! day start in the configured IANA time zone, so DST days are 23 or 25 hours
//! long. The time zone is the one the user picked, never the current system
//! zone, so changing the system zone does not regroup anything.
//!
//! Calendar changes take effect at the start of the next week. The history is
//! a list of segments: each one applies from its `effective_from` until the
//! next one starts, so past weeks keep the grouping they had.

use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};

const MINUTES_PER_DAY: u16 = 24 * 60;
/// 4:00 AM.
pub const DEFAULT_DAY_START_MINUTES: u16 = 4 * 60;

#[derive(Debug, thiserror::Error)]
pub enum CalendarError {
    #[error("unknown time zone {name:?}")]
    UnknownTimeZone {
        name: String,
        #[source]
        source: jiff::Error,
    },
    #[error("day start must be below 24:00, got {0} minutes")]
    InvalidDayStart(u16),
    #[error("weekday offset must be 0 (Monday) to 6 (Sunday), got {0}")]
    InvalidWeekday(i64),
}

/// One calendar setting: time zone, day start and week start.
#[derive(Clone, Debug)]
pub struct CalendarConfig {
    time_zone: String,
    tz: TimeZone,
    day_start_minutes: u16,
    week_start: Weekday,
}

impl PartialEq for CalendarConfig {
    fn eq(&self, other: &Self) -> bool {
        self.time_zone == other.time_zone
            && self.day_start_minutes == other.day_start_minutes
            && self.week_start == other.week_start
    }
}

impl Eq for CalendarConfig {}

impl CalendarConfig {
    /// `time_zone` is an IANA name such as `Asia/Kolkata`; `day_start_minutes`
    /// is minutes after local midnight (240 for 4:00 AM).
    pub fn new(
        time_zone: &str,
        day_start_minutes: u16,
        week_start: Weekday,
    ) -> Result<Self, CalendarError> {
        let tz = TimeZone::get(time_zone).map_err(|source| CalendarError::UnknownTimeZone {
            name: time_zone.to_owned(),
            source,
        })?;
        if day_start_minutes >= MINUTES_PER_DAY {
            return Err(CalendarError::InvalidDayStart(day_start_minutes));
        }
        Ok(Self {
            time_zone: time_zone.to_owned(),
            tz,
            day_start_minutes,
            week_start,
        })
    }

    /// The defaults used until onboarding asks: the system time zone (UTC if
    /// it has no IANA name), days starting at 4:00 AM, weeks on Monday.
    pub fn system_default() -> Self {
        let system = TimeZone::try_system().ok();
        let zone = system
            .as_ref()
            .and_then(TimeZone::iana_name)
            .unwrap_or("UTC");
        Self::new(zone, DEFAULT_DAY_START_MINUTES, Weekday::Monday)
            .or_else(|_| Self::new("UTC", DEFAULT_DAY_START_MINUTES, Weekday::Monday))
            .expect("UTC is always a known time zone")
    }

    pub fn time_zone(&self) -> &str {
        &self.time_zone
    }

    pub fn day_start_minutes(&self) -> u16 {
        self.day_start_minutes
    }

    pub fn week_start(&self) -> Weekday {
        self.week_start
    }

    /// The configured zone, for showing timestamps in local time.
    pub fn tz(&self) -> &TimeZone {
        &self.tz
    }

    /// The zone with its offset at `now`, for example
    /// `Asia/Kolkata (GMT+05:30)` or `Europe/London (GMT+01:00)` in summer.
    pub fn zone_label(&self, now: Timestamp) -> String {
        let secs = self.tz.to_offset(now).seconds();
        let sign = if secs < 0 { '-' } else { '+' };
        let mins = secs.unsigned_abs() / 60;
        format!(
            "{} (GMT{sign}{:02}:{:02})",
            self.time_zone,
            mins / 60,
            mins % 60
        )
    }

    /// The date whose day contains `ts`, ignoring calendar history.
    fn naive_label(&self, ts: Timestamp) -> Date {
        let shift = SignedDuration::from_mins(i64::from(self.day_start_minutes));
        self.tz.to_datetime(ts).saturating_sub(shift).date()
    }

    /// When `date`'s day starts, ignoring calendar history. A day start that
    /// falls in a DST gap moves forward past the gap.
    fn naive_start(&self, date: Date) -> Timestamp {
        let hour = (self.day_start_minutes / 60) as i8;
        let minute = (self.day_start_minutes % 60) as i8;
        let dt: DateTime = date.at(hour, minute, 0, 0);
        self.tz
            .to_timestamp(dt)
            .unwrap_or(if date < Date::default() {
                Timestamp::MIN
            } else {
                Timestamp::MAX
            })
    }
}

#[derive(Clone, Debug)]
struct Segment {
    effective_from: Timestamp,
    /// The first day label of this segment: the previous segment's label for
    /// `effective_from`. `None` for the first segment.
    anchor: Option<Date>,
    config: CalendarConfig,
}

/// A user day: `[start, end)` in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayRange {
    pub date: Date,
    pub start: Timestamp,
    pub end: Timestamp,
}

/// A user week: dates `[start_date, end_date)` covering `[start, end)` in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekRange {
    pub start_date: Date,
    pub end_date: Date,
    pub start: Timestamp,
    pub end: Timestamp,
}

/// The full calendar history.
#[derive(Clone, Debug)]
pub struct Calendar {
    segments: Vec<Segment>,
}

impl Calendar {
    /// A calendar with a single setting that applies to all time.
    pub fn new(config: CalendarConfig) -> Self {
        Self {
            segments: vec![Segment {
                effective_from: Timestamp::MIN,
                anchor: None,
                config,
            }],
        }
    }

    /// Rebuilds a calendar from stored `(effective_from, config)` rows. The
    /// first row applies to all earlier time as well. Returns `None` when
    /// `rows` is empty.
    pub fn from_history(mut rows: Vec<(Timestamp, CalendarConfig)>) -> Option<Self> {
        rows.sort_by_key(|(from, _)| *from);
        let mut rows = rows.into_iter();
        let (_, first) = rows.next()?;
        let mut calendar = Self::new(first);
        for (from, config) in rows {
            calendar.push_segment(from, config);
        }
        Some(calendar)
    }

    /// Every segment as `(effective_from, config)`, oldest first. The first
    /// segment's `effective_from` is `Timestamp::MIN`.
    pub fn history(&self) -> impl Iterator<Item = (Timestamp, &CalendarConfig)> {
        self.segments.iter().map(|s| (s.effective_from, &s.config))
    }

    /// Schedules `config` to apply from the start of the week after `now`,
    /// replacing any change that has not taken effect yet. Returns the
    /// timestamp the change takes effect.
    pub fn schedule_change(&mut self, now: Timestamp, config: CalendarConfig) -> Timestamp {
        while self.segments.len() > 1
            && self.segments.last().is_some_and(|s| s.effective_from > now)
        {
            self.segments.pop();
        }
        let this_week = self.week_of(self.day_of(now));
        if self.config_at(now) == &config {
            return this_week.end;
        }
        self.push_segment(this_week.end, config);
        this_week.end
    }

    fn push_segment(&mut self, effective_from: Timestamp, config: CalendarConfig) {
        let anchor = self.day_of(effective_from);
        self.segments.push(Segment {
            effective_from,
            anchor: Some(anchor),
            config,
        });
    }

    fn segment_at(&self, ts: Timestamp) -> &Segment {
        let idx = self.segments.partition_point(|s| s.effective_from <= ts);
        &self.segments[idx.saturating_sub(1)]
    }

    /// The setting in force at `ts`.
    pub fn config_at(&self, ts: Timestamp) -> &CalendarConfig {
        &self.segment_at(ts).config
    }

    /// The first instant whose day label is `date` or later.
    fn day_start(&self, date: Date) -> Timestamp {
        for (i, seg) in self.segments.iter().enumerate() {
            let seg_end = self
                .segments
                .get(i + 1)
                .map_or(Timestamp::MAX, |next| next.effective_from);
            let candidate = match seg.anchor {
                Some(anchor) if date <= anchor => seg.effective_from,
                _ => seg.effective_from.max(seg.config.naive_start(date)),
            };
            if candidate < seg_end {
                return candidate;
            }
        }
        Timestamp::MAX
    }

    /// The day label for `ts`.
    pub fn day_of(&self, ts: Timestamp) -> Date {
        let seg = self.segment_at(ts);
        let mut date = seg.config.naive_label(ts);
        if let Some(anchor) = seg.anchor {
            date = date.max(anchor);
        }
        // The naive label can be off by one inside a DST fold, where local
        // clock times repeat; settle it against the real day boundaries.
        while date > Date::MIN && ts < self.day_start(date) {
            date = add_days(date, -1);
        }
        while date < Date::MAX && ts >= self.day_start(add_days(date, 1)) {
            date = add_days(date, 1);
        }
        date
    }

    pub fn day_range(&self, date: Date) -> DayRange {
        DayRange {
            date,
            start: self.day_start(date),
            end: self.day_start(add_days(date, 1)),
        }
    }

    /// The week that contains `date`. A week that straddles a calendar change
    /// is cut short at the change, so no day belongs to two weeks.
    pub fn week_of(&self, date: Date) -> WeekRange {
        let seg = self.segment_at(self.day_start(date));
        let back = seg.config.week_start.until(date.weekday());
        let naive_start = add_days(date, -i64::from(back));
        let start_date = match seg.anchor {
            Some(anchor) => naive_start.max(anchor),
            None => naive_start,
        };
        let mut end_date = add_days(naive_start, 7);
        if let Some(next_anchor) = self
            .segments
            .iter()
            .filter_map(|s| s.anchor)
            .find(|anchor| *anchor > date)
        {
            end_date = end_date.min(next_anchor);
        }
        WeekRange {
            start_date,
            end_date,
            start: self.day_start(start_date),
            end: self.day_start(end_date),
        }
    }
}

/// `Weekday` from a Monday-zero offset, as stored in the database.
pub fn weekday_from_offset(offset: i64) -> Result<Weekday, CalendarError> {
    i8::try_from(offset)
        .ok()
        .and_then(|o| Weekday::from_monday_zero_offset(o).ok())
        .ok_or(CalendarError::InvalidWeekday(offset))
}

fn add_days(date: Date, days: i64) -> Date {
    date.saturating_add(Span::new().days(days))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn ts(tz: &str, y: i16, mo: i8, d: i8, h: i8, mi: i8) -> Timestamp {
        TimeZone::get(tz)
            .unwrap()
            .to_timestamp(date(y, mo, d).at(h, mi, 0, 0))
            .unwrap()
    }

    fn kolkata() -> CalendarConfig {
        CalendarConfig::new("Asia/Kolkata", 240, Weekday::Monday).unwrap()
    }

    #[test]
    fn rejects_bad_config() {
        assert!(CalendarConfig::new("Mars/Olympus", 240, Weekday::Monday).is_err());
        assert!(CalendarConfig::new("Asia/Kolkata", 1440, Weekday::Monday).is_err());
        assert!(weekday_from_offset(7).is_err());
        assert_eq!(weekday_from_offset(6).unwrap(), Weekday::Sunday);
    }

    #[test]
    fn day_starts_at_4am() {
        let cal = Calendar::new(kolkata());
        let k = "Asia/Kolkata";
        assert_eq!(cal.day_of(ts(k, 2026, 11, 25, 3, 59)), date(2026, 11, 24));
        assert_eq!(cal.day_of(ts(k, 2026, 11, 25, 4, 0)), date(2026, 11, 25));
        let day = cal.day_range(date(2026, 11, 25));
        assert_eq!(day.start, ts(k, 2026, 11, 25, 4, 0));
        assert_eq!(day.end, ts(k, 2026, 11, 26, 4, 0));
    }

    #[test]
    fn dst_days_have_real_lengths() {
        // London: clocks go forward on 2026-03-29 and back on 2026-10-25.
        let cal =
            Calendar::new(CalendarConfig::new("Europe/London", 240, Weekday::Monday).unwrap());
        let len = |d| {
            let r = cal.day_range(d);
            r.end.duration_since(r.start)
        };
        assert_eq!(len(date(2026, 3, 28)), SignedDuration::from_hours(23));
        assert_eq!(len(date(2026, 10, 24)), SignedDuration::from_hours(25));
        assert_eq!(len(date(2026, 6, 1)), SignedDuration::from_hours(24));
    }

    #[test]
    fn day_start_inside_a_fold_is_monotonic() {
        // New York repeats 1:00-2:00 on 2026-11-01; with a 1:30 day start the
        // second 1:15 is after the day began, so it belongs to Nov 1.
        let cal =
            Calendar::new(CalendarConfig::new("America/New_York", 90, Weekday::Monday).unwrap());
        let start = cal.day_range(date(2026, 11, 1)).start;
        let second_115 = start + SignedDuration::from_mins(45);
        assert_eq!(cal.day_of(second_115), date(2026, 11, 1));
        assert_eq!(
            cal.day_of(start - SignedDuration::from_secs(1)),
            date(2026, 10, 31)
        );
    }

    #[test]
    fn zone_label_shows_current_offset() {
        let london = CalendarConfig::new("Europe/London", 240, Weekday::Monday).unwrap();
        assert_eq!(
            london.zone_label(ts("UTC", 2026, 1, 15, 12, 0)),
            "Europe/London (GMT+00:00)"
        );
        assert_eq!(
            london.zone_label(ts("UTC", 2026, 7, 15, 12, 0)),
            "Europe/London (GMT+01:00)"
        );
        assert_eq!(
            kolkata().zone_label(Timestamp::UNIX_EPOCH),
            "Asia/Kolkata (GMT+05:30)"
        );
    }

    #[test]
    fn week_starts_monday() {
        let cal = Calendar::new(kolkata());
        // 2026-11-25 is a Wednesday.
        let week = cal.week_of(date(2026, 11, 25));
        assert_eq!(week.start_date, date(2026, 11, 23));
        assert_eq!(week.end_date, date(2026, 11, 30));
        assert_eq!(week.start, ts("Asia/Kolkata", 2026, 11, 23, 4, 0));
    }

    #[test]
    fn change_applies_from_next_week_only() {
        let mut cal = Calendar::new(kolkata());
        let k = "Asia/Kolkata";
        let wednesday = ts(k, 2026, 11, 25, 12, 0);
        let six_am = CalendarConfig::new(k, 360, Weekday::Monday).unwrap();
        let from = cal.schedule_change(wednesday, six_am);
        assert_eq!(from, ts(k, 2026, 11, 30, 4, 0));

        // This week and past weeks keep the 4 AM grouping.
        assert_eq!(
            cal.day_range(date(2026, 11, 25)).start,
            ts(k, 2026, 11, 25, 4, 0)
        );
        assert_eq!(
            cal.day_range(date(2026, 11, 18)).start,
            ts(k, 2026, 11, 18, 4, 0)
        );
        assert_eq!(cal.day_of(ts(k, 2026, 11, 29, 5, 0)), date(2026, 11, 29));

        // Monday absorbs the shift (4 AM to Tuesday 6 AM), then 6 AM applies.
        let monday = cal.day_range(date(2026, 11, 30));
        assert_eq!(monday.start, ts(k, 2026, 11, 30, 4, 0));
        assert_eq!(monday.end, ts(k, 2026, 12, 1, 6, 0));
        assert_eq!(cal.day_of(ts(k, 2026, 11, 30, 5, 0)), date(2026, 11, 30));
        assert_eq!(cal.day_of(ts(k, 2026, 12, 2, 5, 0)), date(2026, 12, 1));
        let next_week = cal.week_of(date(2026, 12, 2));
        assert_eq!(next_week.start_date, date(2026, 11, 30));
        assert_eq!(next_week.end, ts(k, 2026, 12, 7, 6, 0));
    }

    #[test]
    fn rescheduling_replaces_pending_change() {
        let mut cal = Calendar::new(kolkata());
        let k = "Asia/Kolkata";
        let now = ts(k, 2026, 11, 25, 12, 0);
        cal.schedule_change(now, CalendarConfig::new(k, 360, Weekday::Monday).unwrap());
        cal.schedule_change(now, CalendarConfig::new(k, 300, Weekday::Monday).unwrap());
        assert_eq!(cal.history().count(), 2);
        assert_eq!(
            cal.config_at(ts(k, 2026, 12, 3, 0, 0)).day_start_minutes(),
            300
        );
        // Scheduling the current setting again just cancels the pending one.
        cal.schedule_change(now, kolkata());
        assert_eq!(cal.history().count(), 1);
    }

    #[test]
    fn week_start_change_shortens_the_transition_week() {
        let mut cal = Calendar::new(kolkata());
        let k = "Asia/Kolkata";
        let sunday_start = CalendarConfig::new(k, 240, Weekday::Sunday).unwrap();
        cal.schedule_change(ts(k, 2026, 11, 25, 12, 0), sunday_start);
        // Old week Mon 23 to Mon 30; the transition week is Mon 30 to Sun 6.
        assert_eq!(cal.week_of(date(2026, 11, 29)).end_date, date(2026, 11, 30));
        let transition = cal.week_of(date(2026, 12, 2));
        assert_eq!(transition.start_date, date(2026, 11, 30));
        assert_eq!(transition.end_date, date(2026, 12, 6));
        let normal = cal.week_of(date(2026, 12, 8));
        assert_eq!(normal.start_date, date(2026, 12, 6));
        assert_eq!(normal.end_date, date(2026, 12, 13));
    }

    #[test]
    fn history_round_trips() {
        let mut cal = Calendar::new(kolkata());
        let k = "Asia/Kolkata";
        cal.schedule_change(
            ts(k, 2026, 11, 25, 12, 0),
            CalendarConfig::new(k, 360, Weekday::Monday).unwrap(),
        );
        let rows = cal.history().map(|(f, c)| (f, c.clone())).collect();
        let rebuilt = Calendar::from_history(rows).unwrap();
        let d = date(2026, 11, 30);
        assert_eq!(rebuilt.day_range(d), cal.day_range(d));
        assert!(Calendar::from_history(Vec::new()).is_none());
    }
}
