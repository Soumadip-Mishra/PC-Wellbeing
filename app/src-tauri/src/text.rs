//! Every user-facing string the Rust side shows (tray, notifications,
//! dialogs) in one place, like `src/strings.ts` for the UI.

use jiff::Timestamp;
use jiff::tz::TimeZone;

pub const APP_NAME: &str = "PC Wellbeing";

pub const OPEN: &str = "Open PC Wellbeing";
pub const PAUSE_HOUR: &str = "Pause tracking for 1 hour";
pub const RESUME: &str = "Resume tracking";
pub const SKIP_BREAK: &str = "Skip this break";
pub const QUIT: &str = "Quit";

pub const QUIT_TITLE: &str = "Quit PC Wellbeing?";
pub const QUIT_BODY: &str = "Screen time and break reminders stop until you open PC Wellbeing again. Time while it is closed shows no usage.";
pub const CANCEL: &str = "Cancel";

pub const BREAK_TITLE: &str = "Time for a break";

pub fn break_body(used: &str) -> String {
    format!(
        "You have been at the screen for {used}. Stand up, stretch and look into the distance for a few minutes."
    )
}

pub fn snooze(mins: i64) -> String {
    format!("Snooze {mins} min")
}

pub fn today(total: &str) -> String {
    format!("Today: {total}")
}

pub fn current(name: &str, time: &str) -> String {
    format!("Now: {name}, {time} today")
}

pub const NO_CURRENT: &str = "Now: no app in focus";
pub const BREAKS_OFF: &str = "Break reminders are off";
pub const BREAKS_PAUSED: &str = "Break reminders are paused";
pub const BREAK_DUE: &str = "Time for a break";

pub fn next_break(mins: i64) -> String {
    if mins == 1 {
        "Next break in 1 min".to_owned()
    } else {
        format!("Next break in {mins} min")
    }
}

pub fn paused_until(time: &str) -> String {
    format!("Tracking paused until {time}")
}

pub const NOT_TRACKING: &str = "Not tracking right now";

pub const EXPORT_TITLE: &str = "Export your data";
pub const EXPORT_LOGS_TITLE: &str = "Export logs";

/// "4h 12m", "2h", "48m" or "0m", like `formatDuration` in the UI.
pub fn duration_mins(mins: i64) -> String {
    let mins = mins.max(0);
    let (h, m) = (mins / 60, mins % 60);
    match (h, m) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// "3:45 PM" in `zone`, or in UTC if the zone is unknown.
pub fn clock_time(at: Timestamp, zone: &str) -> String {
    let tz = TimeZone::get(zone).unwrap_or(TimeZone::UTC);
    let time = at.to_zoned_datetime(tz).time();
    let (hour, suffix) = match time.hour() {
        0 => (12, "AM"),
        h @ 1..=11 => (h, "AM"),
        12 => (12, "PM"),
        h => (h - 12, "PM"),
    };
    format!("{hour}:{:02} {suffix}", time.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_the_ui() {
        assert_eq!(duration_mins(0), "0m");
        assert_eq!(duration_mins(48), "48m");
        assert_eq!(duration_mins(120), "2h");
        assert_eq!(duration_mins(252), "4h 12m");
        assert_eq!(next_break(1), "Next break in 1 min");
        assert_eq!(next_break(23), "Next break in 23 min");
    }

    #[test]
    fn clock_times_use_the_configured_zone() {
        let at: Timestamp = "2026-11-26T10:15:00Z".parse().unwrap();
        assert_eq!(clock_time(at, "Asia/Kolkata"), "3:45 PM");
        assert_eq!(clock_time(at, "UTC"), "10:15 AM");
        let midnight: Timestamp = "2026-11-26T00:05:00Z".parse().unwrap();
        assert_eq!(clock_time(midnight, "Nowhere/Unknown"), "12:05 AM");
    }
}
