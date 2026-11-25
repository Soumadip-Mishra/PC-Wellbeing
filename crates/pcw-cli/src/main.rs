//! `pcw-cli`: a terminal front end for the PC Wellbeing core, used to check
//! the tracker before the desktop app exists.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use pcw_core::calendar::{Calendar, CalendarConfig};
use pcw_core::model::AppId;
use pcw_core::storage::Storage;

const USAGE: &str = "\
Usage: pcw-cli <command> [options]

Commands:
  track    Record foreground time from the focused app until you type q or press Ctrl+D
  today    Show foreground time per app for a day
  spans    Show the stored spans for a day

Options:
  --db <path>          Database file (default: $XDG_DATA_HOME/pc-wellbeing/pcw.db)
  --date <YYYY-MM-DD>  Day for today and spans (default: the current day)
  --titles             Record window titles while tracking (off by default)
  -h, --help           Show this help";

const DEFAULT_IDLE_THRESHOLD_SECS: u64 = 5 * 60;
const DEFAULT_DAY_START_MINUTES: u16 = 4 * 60;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Track,
    Today,
    Spans,
}

#[derive(Debug, PartialEq, Eq)]
struct Args {
    command: Command,
    db: Option<PathBuf>,
    date: Option<Date>,
    titles: bool,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Args>> {
    let mut args = args.into_iter();
    let command = match args.next().as_deref() {
        None | Some("-h" | "--help" | "help") => return Ok(None),
        Some("track") => Command::Track,
        Some("today") => Command::Today,
        Some("spans") => Command::Spans,
        Some(other) => bail!("unknown command {other:?}\n\n{USAGE}"),
    };
    let mut parsed = Args {
        command,
        db: None,
        date: None,
        titles: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => parsed.db = Some(args.next().context("--db needs a path")?.into()),
            "--date" => {
                let value = args.next().context("--date needs a YYYY-MM-DD value")?;
                parsed.date = Some(
                    value
                        .parse()
                        .with_context(|| format!("invalid date {value:?}"))?,
                );
            }
            "--titles" => parsed.titles = true,
            "-h" | "--help" => return Ok(None),
            other => bail!("unknown option {other:?}\n\n{USAGE}"),
        }
    }
    Ok(Some(parsed))
}

fn main() -> Result<()> {
    let Some(args) = parse_args(std::env::args().skip(1))? else {
        println!("{USAGE}");
        return Ok(());
    };
    let path = match args.db.clone() {
        Some(path) => path,
        None => default_db_path()?,
    };
    let mut db = Storage::open(&path).with_context(|| format!("opening {}", path.display()))?;
    let calendar = ensure_calendar(&mut db)?;

    match args.command {
        Command::Track => track(&mut db, &calendar, args.titles, &path),
        Command::Today => today(&db, &calendar, args.date),
        Command::Spans => spans(&db, &calendar, args.date),
    }
}

fn default_db_path() -> Result<PathBuf> {
    let data_home = match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = std::env::var_os("HOME").context("neither XDG_DATA_HOME nor HOME is set")?;
            PathBuf::from(home).join(".local/share")
        }
    };
    let dir = data_home.join("pc-wellbeing");
    create_private_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir.join("pcw.db"))
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Loads the calendar, creating one from the system time zone on first use.
/// The desktop app will ask for these values during onboarding instead.
fn ensure_calendar(db: &mut Storage) -> Result<Calendar> {
    if let Some(calendar) = db.load_calendar()? {
        return Ok(calendar);
    }
    let system = TimeZone::try_system().ok();
    let zone = system
        .as_ref()
        .and_then(TimeZone::iana_name)
        .unwrap_or("UTC");
    let config = CalendarConfig::new(zone, DEFAULT_DAY_START_MINUTES, Weekday::Monday)?;
    eprintln!(
        "First run: calendar set to {}, day starts 4:00 AM, weeks start Monday.",
        config.zone_label(Timestamp::now())
    );
    let calendar = Calendar::new(config);
    db.save_calendar(&calendar)?;
    Ok(calendar)
}

fn idle_threshold(db: &Storage) -> Result<Duration> {
    let secs = match db.setting("idle_threshold_secs")? {
        Some(value) => value
            .parse()
            .with_context(|| format!("invalid idle_threshold_secs setting {value:?}"))?,
        None => DEFAULT_IDLE_THRESHOLD_SECS,
    };
    Ok(Duration::from_secs(secs))
}

#[cfg(target_os = "linux")]
fn track(db: &mut Storage, calendar: &Calendar, record_titles: bool, path: &Path) -> Result<()> {
    use pcw_core::platform::gnome::{EXTENSION_UUID, Gnome};
    use pcw_core::platform::{self, Health};
    use pcw_core::sessionizer::{Sessionizer, SessionizerConfig};

    const POLL_INTERVAL: Duration = Duration::from_secs(1);

    let threshold = idle_threshold(db)?;
    let mut gnome = Gnome::connect().context("connecting to the session D-Bus")?;
    let mut sessionizer = Sessionizer::new(SessionizerConfig {
        record_titles,
        ..SessionizerConfig::default()
    });
    let tz = calendar.config_at(Timestamp::now()).tz().clone();

    // Stop on "q" or end of input so the open span is closed cleanly. A kill
    // loses at most the last 30 s, thanks to the periodic flush.
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(l) if l.trim() == "q" => break,
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        let _ = stop_tx.send(());
    });

    println!(
        "Tracking into {} (idle after {} min). Type q and Enter, or press Ctrl+D, to stop.",
        path.display(),
        threshold.as_secs() / 60
    );
    let mut last_state = String::new();
    let mut last_health = Health::default();
    let mut last_app: Option<AppId> = None;

    loop {
        let now = Timestamp::now();
        let reading = platform::poll(&mut gnome, threshold);

        if reading.health != last_health {
            if let Some(e) = &reading.health.focus {
                eprintln!(
                    "! Focused app unavailable, counting as Unknown app. Is the {EXTENSION_UUID} \
                     extension enabled? ({e})"
                );
            } else if last_health.focus.is_some() {
                eprintln!("Focused app available again.");
            }
            for (source, err) in [
                ("idle monitor", &reading.health.idle),
                ("lock state", &reading.health.lock),
                ("idle inhibitors", &reading.health.keep_awake),
            ] {
                if let Some(e) = err {
                    eprintln!("! {source} unavailable: {e}");
                }
            }
            last_health = reading.health.clone();
        }

        if let Some(window) = &reading.window
            && last_app.as_ref() != Some(&window.focus.app_id)
        {
            db.remember_app_name(&window.focus.app_id, &window.name)?;
            last_app = Some(window.focus.app_id.clone());
        }

        let obs = &reading.observed;
        let state = match &reading.window {
            _ if obs.locked => "locked".to_owned(),
            _ if obs.idle && !obs.keep_awake => "idle".to_owned(),
            None => "no window focused".to_owned(),
            Some(w) => {
                let awake = if obs.idle { "  [kept awake]" } else { "" };
                let title = w.focus.title.as_deref().filter(|_| record_titles);
                match title {
                    Some(t) => format!("{} ({}){awake}  {t}", w.focus.app_id, w.name),
                    None => format!("{} ({}){awake}", w.focus.app_id, w.name),
                }
            }
        };
        if state != last_state {
            println!(
                "{}  {state}",
                tz.to_datetime(now).time().strftime("%H:%M:%S")
            );
            last_state = state;
        }

        db.apply(&sessionizer.observe(now, reading.observed))?;

        match stop_rx.recv_timeout(POLL_INTERVAL) {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    db.apply(&sessionizer.finish(Timestamp::now()))?;
    println!("Stopped.");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn track(_: &mut Storage, _: &Calendar, _: bool, _: &Path) -> Result<()> {
    bail!("tracking is only implemented for GNOME on Linux so far")
}

fn today(db: &Storage, calendar: &Calendar, date: Option<Date>) -> Result<()> {
    let date = date.unwrap_or_else(|| calendar.day_of(Timestamp::now()));
    let day = calendar.day_range(date);
    let usage = db.foreground_by_app(day.start, day.end)?;
    let total = db.foreground_total(day.start, day.end)?;

    println!("{date}  total {}", format_duration(total));
    let longest = usage.first().map_or(SignedDuration::ZERO, |u| u.duration);
    for app in &usage {
        let name = db
            .app_name(&app.app_id)?
            .unwrap_or_else(|| app.app_id.to_string());
        println!(
            "  {name:<28} {:>8}  {}",
            format_duration(app.duration),
            bar(app.duration, longest, 20)
        );
    }
    if usage.is_empty() {
        println!("  No usage recorded.");
    }
    Ok(())
}

fn spans(db: &Storage, calendar: &Calendar, date: Option<Date>) -> Result<()> {
    let date = date.unwrap_or_else(|| calendar.day_of(Timestamp::now()));
    let day = calendar.day_range(date);
    let tz = calendar.config_at(day.start).tz();
    let time = |ts: Timestamp| tz.to_datetime(ts).strftime("%m-%d %H:%M:%S").to_string();
    for span in db.spans(day.start, day.end)? {
        println!(
            "{} - {}  {:>8}  {:<10} {}{}",
            time(span.start),
            time(span.end),
            format_duration(span.duration()),
            span.kind.as_str(),
            span.app_id,
            span.title.map(|t| format!("  {t}")).unwrap_or_default()
        );
    }
    Ok(())
}

fn format_duration(d: SignedDuration) -> String {
    let secs = d.as_secs().max(0);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, _) => format!("{m}m {s:02}s"),
        _ => format!("{h}h {m:02}m"),
    }
}

fn bar(value: SignedDuration, max: SignedDuration, width: usize) -> String {
    if max.is_zero() {
        return String::new();
    }
    let filled = (value.as_secs_f64() / max.as_secs_f64() * width as f64).round() as usize;
    "#".repeat(filled.clamp(1, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Option<Args>> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_commands_and_options() {
        let parsed = args(&["spans", "--db", "x.db", "--date", "2026-11-25", "--titles"])
            .unwrap()
            .unwrap();
        assert_eq!(
            parsed,
            Args {
                command: Command::Spans,
                db: Some("x.db".into()),
                date: Some(jiff::civil::date(2026, 11, 25)),
                titles: true,
            }
        );
        assert!(args(&[]).unwrap().is_none());
        assert!(args(&["track", "--help"]).unwrap().is_none());
        assert!(args(&["dance"]).is_err());
        assert!(args(&["today", "--date"]).is_err());
        assert!(args(&["today", "--date", "25/11/2026"]).is_err());
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(SignedDuration::from_secs(45)), "45s");
        assert_eq!(
            format_duration(SignedDuration::from_secs(12 * 60 + 5)),
            "12m 05s"
        );
        assert_eq!(
            format_duration(SignedDuration::from_secs(3 * 3600 + 7 * 60)),
            "3h 07m"
        );
    }

    #[test]
    fn bars_scale_to_the_longest() {
        let min = SignedDuration::from_mins;
        assert_eq!(bar(min(60), min(60), 20).len(), 20);
        assert_eq!(bar(min(30), min(60), 20).len(), 10);
        assert_eq!(bar(SignedDuration::from_secs(1), min(60), 20).len(), 1);
        assert_eq!(bar(min(1), SignedDuration::ZERO, 20), "");
    }
}
