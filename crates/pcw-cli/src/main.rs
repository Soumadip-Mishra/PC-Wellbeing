//! `pcw-cli`: a terminal front end for the PC Wellbeing core, used to check
//! the tracker before the desktop app exists.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use pcw_core::background::DEFAULT_CPU_THRESHOLD;
use pcw_core::calendar::{Calendar, CalendarConfig};
use pcw_core::model::{AppId, Reason};
use pcw_core::storage::Storage;

const USAGE: &str = "\
Usage: pcw-cli <command> [options]

Commands:
  track              Record foreground and background time until you type q or press Ctrl+D
  today              Show foreground and background time per app for a day
  spans              Show the stored spans for a day
  exclude <app-id>   Stop tracking an app (Don't track this app)
  include <app-id>   Track an excluded app again
  cpu-report <file>  Summarize a CPU log written by track --cpu-log

Options:
  --db <path>          Database file (default: $XDG_DATA_HOME/pc-wellbeing/pcw.db)
  --date <YYYY-MM-DD>  Day for today and spans (default: the current day)
  --titles             Record window titles while tracking (off by default)
  --cpu-log <file>     While tracking, append every app's CPU use to a CSV file,
                       to calibrate the background CPU threshold
  -h, --help           Show this help";

const DEFAULT_IDLE_THRESHOLD_SECS: u64 = 5 * 60;
const DEFAULT_DAY_START_MINUTES: u16 = 4 * 60;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Track,
    Today,
    Spans,
    Exclude(AppId),
    Include(AppId),
    CpuReport(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
struct Args {
    command: Command,
    db: Option<PathBuf>,
    date: Option<Date>,
    titles: bool,
    cpu_log: Option<PathBuf>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Args>> {
    let mut args = args.into_iter();
    let command = match args.next().as_deref() {
        None | Some("-h" | "--help" | "help") => return Ok(None),
        Some("track") => Command::Track,
        Some("today") => Command::Today,
        Some("spans") => Command::Spans,
        Some(cmd @ ("exclude" | "include")) => {
            let app = AppId::new(
                args.next()
                    .with_context(|| format!("{cmd} needs an app ID"))?,
            );
            if cmd == "exclude" {
                Command::Exclude(app)
            } else {
                Command::Include(app)
            }
        }
        Some("cpu-report") => {
            Command::CpuReport(args.next().context("cpu-report needs a file")?.into())
        }
        Some(other) => bail!("unknown command {other:?}\n\n{USAGE}"),
    };
    let mut parsed = Args {
        command,
        db: None,
        date: None,
        titles: false,
        cpu_log: None,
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
            "--cpu-log" => {
                parsed.cpu_log = Some(args.next().context("--cpu-log needs a file")?.into());
            }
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
        Command::Track => track(
            &mut db,
            &calendar,
            &TrackOptions {
                record_titles: args.titles,
                db_path: path,
                cpu_log: args.cpu_log,
            },
        ),
        Command::Today => today(&db, &calendar, args.date),
        Command::Spans => spans(&db, &calendar, args.date),
        Command::Exclude(app) => {
            db.set_excluded(&app, true)?;
            println!("No longer tracking {app}. A running tracker picks this up within seconds.");
            Ok(())
        }
        Command::Include(app) => {
            db.set_excluded(&app, false)?;
            println!("Tracking {app} again.");
            Ok(())
        }
        Command::CpuReport(file) => cpu_report(&db, &file),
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

/// The background CPU threshold in percent of one core.
fn cpu_threshold(db: &Storage) -> Result<f64> {
    match db.setting("background_cpu_percent")? {
        Some(value) => value
            .parse::<f64>()
            .ok()
            .filter(|p| p.is_finite() && *p >= 0.0)
            .with_context(|| format!("invalid background_cpu_percent setting {value:?}")),
        None => Ok(DEFAULT_CPU_THRESHOLD),
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct TrackOptions {
    record_titles: bool,
    db_path: PathBuf,
    cpu_log: Option<PathBuf>,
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
fn track(db: &mut Storage, calendar: &Calendar, options: &TrackOptions) -> Result<()> {
    use pcw_core::background::{BackgroundConfig, BackgroundSessionizer, Rules, active_apps};
    use pcw_core::platform::gnome::{EXTENSION_UUID, Gnome};
    use pcw_core::platform::linux::LinuxBackground;
    use pcw_core::platform::{self, BackgroundHealth, BackgroundSource, Health};
    use pcw_core::sessionizer::{Sessionizer, SessionizerConfig};

    const POLL_INTERVAL: Duration = Duration::from_secs(1);

    let threshold = idle_threshold(db)?;
    let cpu_threshold = cpu_threshold(db)?;
    let mut gnome = Gnome::connect().context("connecting to the session D-Bus")?;
    let mut sessionizer = Sessionizer::new(SessionizerConfig {
        record_titles: options.record_titles,
        ..SessionizerConfig::default()
    });
    let mut background = match LinuxBackground::start() {
        Ok(source) => Some(source),
        Err(e) => {
            eprintln!("! Background time unavailable, recording foreground only: {e}");
            None
        }
    };
    let mut bg_sessionizer = BackgroundSessionizer::new(BackgroundConfig::default());
    let bg_interval = bg_sessionizer.config().sample_interval;
    let mut cpu_log = options.cpu_log.as_deref().map(CpuLog::open).transpose()?;
    let tz = calendar.config_at(Timestamp::now()).tz().clone();
    let clock = |ts: Timestamp| tz.to_datetime(ts).time().strftime("%H:%M:%S").to_string();

    // Stop on "q" or end of input so open spans are closed cleanly. A kill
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
        "Tracking into {} (idle after {} min, background CPU over {cpu_threshold}% of a core). \
         Type q and Enter, or press Ctrl+D, to stop.",
        options.db_path.display(),
        threshold.as_secs() / 60
    );
    let mut last_state = String::new();
    let mut last_health = Health::default();
    let mut last_bg_health = BackgroundHealth::default();
    let mut last_bg_state = String::new();
    let mut last_app: Option<AppId> = None;
    let mut excluded = db.excluded_apps()?;
    let mut next_bg_sample = Timestamp::now();

    loop {
        let now = Timestamp::now();
        let mut reading = platform::poll(&mut gnome, threshold);
        reading.exclude(&excluded);
        if let (Some(source), Some(window)) = (&mut background, &reading.window) {
            source.window_focused(window);
        }
        if reading.observed.idle
            && let Some(source) = &mut background
            && let Ok(playing) = source.playing()
        {
            reading.credit_audio(&playing);
        }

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
            if !excluded.contains(&window.focus.app_id) {
                db.remember_app_name(&window.focus.app_id, &window.name)?;
            }
            last_app = Some(window.focus.app_id.clone());
        }

        let obs = &reading.observed;
        let state = match &reading.window {
            _ if obs.locked => "locked".to_owned(),
            _ if obs.idle && !obs.keep_awake => "idle".to_owned(),
            Some(w) if obs.focus.is_none() => format!("{} (not tracked)", w.focus.app_id),
            None => "no window focused".to_owned(),
            Some(w) => {
                let awake = if obs.idle { "  [kept awake]" } else { "" };
                let title = w.focus.title.as_deref().filter(|_| options.record_titles);
                match title {
                    Some(t) => format!("{} ({}){awake}  {t}", w.focus.app_id, w.name),
                    None => format!("{} ({}){awake}", w.focus.app_id, w.name),
                }
            }
        };
        if state != last_state {
            println!("{}  {state}", clock(now));
            last_state = state;
        }

        let locked = reading.observed.locked;
        let focused = reading.window.as_ref().map(|w| w.focus.app_id.clone());
        db.apply(&sessionizer.observe(now, reading.observed))?;

        if let Some(source) = &mut background
            && now >= next_bg_sample
        {
            next_bg_sample = now + bg_interval;
            excluded = db.excluded_apps()?;
            let sample = source.sample();

            if sample.health != last_bg_health {
                for (what, err, was) in [
                    ("Background CPU", &sample.health.cpu, &last_bg_health.cpu),
                    (
                        "Audio playback",
                        &sample.health.audio,
                        &last_bg_health.audio,
                    ),
                ] {
                    match (err, was) {
                        (Some(e), _) => eprintln!("! {what} unavailable: {e}"),
                        (None, Some(_)) => eprintln!("{what} available again."),
                        (None, None) => {}
                    }
                }
                last_bg_health = sample.health.clone();
            }

            if let Some(log) = &mut cpu_log
                && !locked
            {
                log.write(now, &sample.activity, focused.as_ref())?;
            }

            let active = active_apps(
                &sample.activity,
                &Rules {
                    cpu_threshold,
                    foreground: sessionizer.current().map(|f| &f.app_id),
                    locked,
                    excluded: &excluded,
                },
            );
            let bg_state = describe_background(&active);
            if bg_state != last_bg_state {
                println!("{}  background: {bg_state}", clock(now));
                last_bg_state = bg_state;
            }
            db.apply(&bg_sessionizer.sample(now, &active))?;
        }

        match stop_rx.recv_timeout(POLL_INTERVAL) {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    db.apply(&sessionizer.finish(Timestamp::now()))?;
    db.apply(&bg_sessionizer.finish())?;
    println!("Stopped.");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn track(_: &mut Storage, _: &Calendar, _: &TrackOptions) -> Result<()> {
    bail!("tracking is only implemented for GNOME on Linux so far")
}

/// A CSV of every app's CPU use per background sample, kept for a day to
/// calibrate the background CPU threshold. Locked time is not logged.
#[cfg(target_os = "linux")]
struct CpuLog {
    file: std::fs::File,
}

#[cfg(target_os = "linux")]
impl CpuLog {
    fn open(path: &Path) -> Result<Self> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .with_context(|| format!("opening {}", path.display()))?;
        if file.metadata()?.len() == 0 {
            writeln!(file, "{CPU_LOG_HEADER}")?;
        }
        Ok(Self { file })
    }

    fn write(
        &mut self,
        now: Timestamp,
        activity: &pcw_core::background::Activity,
        focused: Option<&AppId>,
    ) -> Result<()> {
        use std::fmt::Write as _;
        let mut rows = String::new();
        for (app, percent) in &activity.cpu {
            let _ = writeln!(
                rows,
                "{now},{app},{percent:.2},{},{}",
                u8::from(Some(app) == focused),
                u8::from(activity.audio.contains(app))
            );
        }
        self.file.write_all(rows.as_bytes())?;
        Ok(())
    }
}

const CPU_LOG_HEADER: &str = "time,app_id,cpu_percent,focused,audio";

/// CPU readings per app from a CPU log, keeping only samples where the app
/// was neither focused nor playing audio: the ones the threshold decides.
fn parse_cpu_log(text: &str) -> Result<BTreeMap<String, Vec<f64>>> {
    let mut samples: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() || line == CPU_LOG_HEADER {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        let [_, app, percent, focused, audio] = fields.as_slice() else {
            bail!("line {}: expected 5 fields, got {line:?}", i + 1);
        };
        let percent: f64 = percent
            .parse()
            .with_context(|| format!("line {}: invalid CPU value {percent:?}", i + 1))?;
        if *focused == "0" && *audio == "0" {
            samples.entry((*app).to_owned()).or_default().push(percent);
        }
    }
    Ok(samples)
}

#[derive(Debug, PartialEq)]
struct CpuStats {
    app: String,
    samples: usize,
    median: f64,
    p95: f64,
    max: f64,
    /// Share of samples above the threshold, 0 to 1.
    over: f64,
}

fn summarize_cpu(samples: BTreeMap<String, Vec<f64>>, threshold: f64) -> Vec<CpuStats> {
    let mut stats: Vec<CpuStats> = samples
        .into_iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(app, mut values)| {
            values.sort_by(f64::total_cmp);
            let n = values.len();
            // Nearest-rank percentile.
            let rank = |p: f64| values[((p * n as f64).ceil() as usize).clamp(1, n) - 1];
            CpuStats {
                median: rank(0.5),
                p95: rank(0.95),
                max: values[n - 1],
                over: values.iter().filter(|v| **v > threshold).count() as f64 / n as f64,
                samples: n,
                app,
            }
        })
        .collect();
    stats.sort_by(|a, b| b.p95.total_cmp(&a.p95).then_with(|| a.app.cmp(&b.app)));
    stats
}

fn cpu_report(db: &Storage, file: &Path) -> Result<()> {
    let threshold = cpu_threshold(db)?;
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let stats = summarize_cpu(parse_cpu_log(&text)?, threshold);
    if stats.is_empty() {
        println!("No unfocused, silent samples in {} yet.", file.display());
        return Ok(());
    }
    println!("CPU of apps while unfocused and silent, in % of one core (threshold {threshold}%):");
    println!(
        "  {:<36} {:>7} {:>7} {:>7} {:>7} {:>6}",
        "app", "samples", "median", "p95", "max", "over"
    );
    for s in &stats {
        let name = db
            .app_name(&AppId::new(s.app.clone()))?
            .unwrap_or_else(|| s.app.clone());
        println!(
            "  {name:<36} {:>7} {:>7.2} {:>7.2} {:>7.2} {:>5.1}%",
            s.samples,
            s.median,
            s.p95,
            s.max,
            s.over * 100.0
        );
    }
    println!(
        "\"over\" is the share of samples that counted as background time. Apps you left idle \
         should be near 0%; if one is not, the threshold should rise just above its p95."
    );
    Ok(())
}

/// "none" or "music (audio), org.gnome.Ptyxis (cpu)".
fn describe_background(active: &BTreeMap<AppId, Reason>) -> String {
    if active.is_empty() {
        return "none".to_owned();
    }
    active
        .iter()
        .map(|(app, reason)| format!("{app} ({})", reason.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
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

    // Background apps are listed on their own and never summed together.
    let background = db.background_by_app(day.start, day.end)?;
    if !background.is_empty() {
        println!("\nActive in background");
        let longest = background[0].duration;
        for app in &background {
            let name = db
                .app_name(&app.app_id)?
                .unwrap_or_else(|| app.app_id.to_string());
            let reasons: Vec<&str> = app.reasons.iter().map(|r| r.as_str()).collect();
            println!(
                "  {name:<28} {:>8}  {:<20} {}",
                format_duration(app.duration),
                bar(app.duration, longest, 20),
                reasons.join(", ")
            );
        }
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
            "{} - {}  {:>8}  {:<16} {}{}",
            time(span.start),
            time(span.end),
            format_duration(span.duration()),
            match span.reason {
                Some(reason) => format!("{}/{}", span.kind.as_str(), reason.as_str()),
                None => span.kind.as_str().to_owned(),
            },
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
        let parsed = args(&[
            "spans",
            "--db",
            "x.db",
            "--date",
            "2026-11-25",
            "--titles",
            "--cpu-log",
            "c.csv",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            parsed,
            Args {
                command: Command::Spans,
                db: Some("x.db".into()),
                date: Some(jiff::civil::date(2026, 11, 25)),
                titles: true,
                cpu_log: Some("c.csv".into()),
            }
        );
        let command = |list: &[&str]| args(list).unwrap().unwrap().command;
        assert_eq!(
            command(&["exclude", "org.gnome.Ptyxis"]),
            Command::Exclude(AppId::new("org.gnome.Ptyxis"))
        );
        assert_eq!(
            command(&["include", "code"]),
            Command::Include(AppId::new("code"))
        );
        assert_eq!(
            command(&["cpu-report", "c.csv"]),
            Command::CpuReport("c.csv".into())
        );
        assert!(args(&["exclude"]).is_err());
        assert!(args(&["cpu-report"]).is_err());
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
    fn describes_background_apps() {
        assert_eq!(describe_background(&BTreeMap::new()), "none");
        let active: BTreeMap<AppId, Reason> = [
            (AppId::new("music"), Reason::Audio),
            (AppId::new("org.gnome.Ptyxis"), Reason::Cpu),
        ]
        .into();
        assert_eq!(
            describe_background(&active),
            "music (audio), org.gnome.Ptyxis (cpu)"
        );
    }

    #[test]
    fn cpu_report_keeps_unfocused_silent_samples() {
        let mut log = format!("{CPU_LOG_HEADER}\n");
        for i in 1..=20 {
            log.push_str(&format!("2026-11-25T10:00:{i:02}Z,tray,{}.00,0,0\n", i % 4));
        }
        log.push_str("2026-11-25T10:01:00Z,tray,99.00,1,0\n");
        log.push_str("2026-11-25T10:01:00Z,music,40.00,0,1\n");
        log.push_str("2026-11-25T10:01:00Z,idle,0.00,0,0\n");
        let samples = parse_cpu_log(&log).unwrap();
        assert_eq!(samples.keys().collect::<Vec<_>>(), ["idle", "tray"]);

        let stats = summarize_cpu(samples, 2.0);
        assert_eq!(
            stats[0],
            CpuStats {
                app: "tray".into(),
                samples: 20,
                median: 1.0,
                p95: 3.0,
                max: 3.0,
                over: 0.25,
            }
        );
        assert_eq!(stats[1].app, "idle");
        assert_eq!(stats[1].over, 0.0);

        assert!(parse_cpu_log("2026,tray,1.0\n").is_err());
        assert!(parse_cpu_log("2026,tray,lots,0,0\n").is_err());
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
