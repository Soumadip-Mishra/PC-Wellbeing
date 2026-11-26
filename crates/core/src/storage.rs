//! SQLite storage: schema, migrations, span writes and aggregate queries.
//!
//! Timestamps are stored as UTC milliseconds since the Unix epoch. Spans are
//! stored whole; queries clip them to the requested range, so a session that
//! crosses the day start is split between the two days at read time and a
//! calendar change never rewrites stored rows.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::calendar::{Calendar, CalendarConfig, CalendarError, weekday_from_offset};
use crate::categories::Category;
use crate::model::{AppId, AppUsage, BackgroundUsage, EventKind, Reason, Span};
use crate::sessionizer::{SpanKey, SpanOp};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("database error")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not prepare the database file")]
    Io(#[from] std::io::Error),
    #[error("stored calendar setting is invalid")]
    Calendar(#[from] CalendarError),
    #[error("no open span for {0:?}")]
    UnknownSpan(SpanKey),
    #[error("invalid stored value: {0}")]
    Corrupt(String),
    #[error("database schema version {0} is newer than this app supports")]
    TooNew(i64),
}

pub type Result<T, E = StorageError> = std::result::Result<T, E>;

/// Schema migrations; entry `i` upgrades `user_version` from `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[r"
    CREATE TABLE events (
        id       INTEGER PRIMARY KEY,
        start_ts INTEGER NOT NULL,
        end_ts   INTEGER NOT NULL,
        app_id   TEXT    NOT NULL,
        kind     TEXT    NOT NULL CHECK (kind IN ('foreground', 'background')),
        reason   TEXT             CHECK (reason IN ('audio', 'cpu', 'net')),
        title    TEXT,
        CHECK (end_ts >= start_ts)
    );
    CREATE INDEX events_end_ts ON events (end_ts);

    CREATE TABLE calendar_config (
        effective_from INTEGER PRIMARY KEY,
        time_zone      TEXT    NOT NULL,
        day_start      INTEGER NOT NULL CHECK (day_start BETWEEN 0 AND 1439),
        week_start     INTEGER NOT NULL CHECK (week_start BETWEEN 0 AND 6)
    );

    CREATE TABLE app_meta (
        app_id       TEXT PRIMARY KEY,
        display_name TEXT,
        icon_path    TEXT,
        category     TEXT,
        excluded     INTEGER NOT NULL DEFAULT 0 CHECK (excluded IN (0, 1))
    );

    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
"];

pub struct Storage {
    conn: Connection,
    open_rows: HashMap<SpanKey, i64>,
}

impl Storage {
    /// Opens or creates the database at `path`. On Unix the file is
    /// readable and writable by its owner only (0600).
    pub fn open(path: &Path) -> Result<Self> {
        restrict_permissions(path)?;
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        Ok(Self {
            conn,
            open_rows: HashMap::new(),
        })
    }

    /// Applies sessionizer ops in one transaction.
    pub fn apply(&mut self, ops: &[SpanOp]) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        for op in ops {
            match op {
                SpanOp::Open { key, span } => {
                    let id = insert_span(&tx, span)?;
                    self.open_rows.insert(*key, id);
                }
                SpanOp::Extend { key, end } => {
                    let id = *self
                        .open_rows
                        .get(key)
                        .ok_or(StorageError::UnknownSpan(*key))?;
                    set_end(&tx, id, *end)?;
                }
                SpanOp::Close { key, end } => {
                    let id = self
                        .open_rows
                        .remove(key)
                        .ok_or(StorageError::UnknownSpan(*key))?;
                    set_end(&tx, id, *end)?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Spans overlapping `[start, end)`, unclipped, oldest first.
    pub fn spans(&self, start: Timestamp, end: Timestamp) -> Result<Vec<Span>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT start_ts, end_ts, app_id, kind, reason, title FROM events
             WHERE end_ts > ?1 AND start_ts < ?2
             ORDER BY start_ts, id",
        )?;
        let rows = stmt.query_map(params![ms(start), ms(end)], span_row)?;
        rows.map(|row| row?.try_into()).collect()
    }

    /// One app's spans overlapping `[start, end)`, unclipped, oldest first.
    pub fn spans_of(&self, app_id: &AppId, start: Timestamp, end: Timestamp) -> Result<Vec<Span>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT start_ts, end_ts, app_id, kind, reason, title FROM events
             WHERE end_ts > ?1 AND start_ts < ?2 AND app_id = ?3
             ORDER BY start_ts, id",
        )?;
        let rows = stmt.query_map(params![ms(start), ms(end), app_id.as_str()], span_row)?;
        rows.map(|row| row?.try_into()).collect()
    }

    /// Foreground time per app inside `[start, end)`, largest first.
    pub fn foreground_by_app(&self, start: Timestamp, end: Timestamp) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT app_id, SUM(MIN(end_ts, ?2) - MAX(start_ts, ?1)) AS total
             FROM events
             WHERE kind = 'foreground' AND end_ts > ?1 AND start_ts < ?2
             GROUP BY app_id
             HAVING total > 0
             ORDER BY total DESC, app_id",
        )?;
        let rows = stmt.query_map(params![ms(start), ms(end)], |row| {
            Ok(AppUsage {
                app_id: AppId::new(row.get::<_, String>(0)?),
                duration: SignedDuration::from_millis(row.get(1)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Total foreground time inside `[start, end)`.
    pub fn foreground_total(&self, start: Timestamp, end: Timestamp) -> Result<SignedDuration> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(MIN(end_ts, ?2) - MAX(start_ts, ?1)), 0)
             FROM events
             WHERE kind = 'foreground' AND end_ts > ?1 AND start_ts < ?2",
            params![ms(start), ms(end)],
            |row| row.get(0),
        )?;
        Ok(SignedDuration::from_millis(total))
    }

    /// Background time per app inside `[start, end)`, largest first. Apps are
    /// never summed together, so there is no background total.
    pub fn background_by_app(
        &self,
        start: Timestamp,
        end: Timestamp,
    ) -> Result<Vec<BackgroundUsage>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT app_id, SUM(MIN(end_ts, ?2) - MAX(start_ts, ?1)) AS total,
                    GROUP_CONCAT(DISTINCT reason)
             FROM events
             WHERE kind = 'background' AND end_ts > ?1 AND start_ts < ?2
             GROUP BY app_id
             HAVING total > 0
             ORDER BY total DESC, app_id",
        )?;
        let rows = stmt.query_map(params![ms(start), ms(end)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (app_id, total, reasons) = row?;
            let mut reasons = reasons
                .unwrap_or_default()
                .split(',')
                .filter(|r| !r.is_empty())
                .map(|r| {
                    Reason::parse(r).ok_or_else(|| StorageError::Corrupt(format!("reason {r:?}")))
                })
                .collect::<Result<Vec<_>>>()?;
            reasons.sort();
            Ok(BackgroundUsage {
                app_id: AppId::new(app_id),
                duration: SignedDuration::from_millis(total),
                reasons,
            })
        })
        .collect()
    }

    /// Start of the oldest stored span, if any.
    pub fn earliest_start(&self) -> Result<Option<Timestamp>> {
        let first: Option<i64> =
            self.conn
                .query_row("SELECT MIN(start_ts) FROM events", [], |row| row.get(0))?;
        first.map(from_ms).transpose()
    }

    /// The stored calendar history, or `None` before onboarding sets it.
    pub fn load_calendar(&self) -> Result<Option<Calendar>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT effective_from, time_zone, day_start, week_start
             FROM calendar_config ORDER BY effective_from",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        let mut history = Vec::new();
        for row in rows {
            let (from, zone, day_start, week_start) = row?;
            let day_start = u16::try_from(day_start)
                .map_err(|_| StorageError::Corrupt(format!("day start {day_start}")))?;
            let config = CalendarConfig::new(&zone, day_start, weekday_from_offset(week_start)?)?;
            history.push((from_ms(from)?, config));
        }
        Ok(Calendar::from_history(history))
    }

    /// The stored calendar, or a new one from
    /// [`CalendarConfig::system_default`], saved so later runs group days the
    /// same way. The flag is `true` when the calendar was just created.
    pub fn calendar_or_default(&mut self) -> Result<(Calendar, bool)> {
        if let Some(calendar) = self.load_calendar()? {
            return Ok((calendar, false));
        }
        let calendar = Calendar::new(CalendarConfig::system_default());
        self.save_calendar(&calendar)?;
        Ok((calendar, true))
    }

    /// Replaces the stored calendar history with `calendar`'s.
    pub fn save_calendar(&mut self, calendar: &Calendar) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM calendar_config", [])?;
        for (from, config) in calendar.history() {
            tx.execute(
                "INSERT INTO calendar_config (effective_from, time_zone, day_start, week_start)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    ms(from),
                    config.time_zone(),
                    config.day_start_minutes(),
                    config.week_start().to_monday_zero_offset(),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Records the display name the platform reports for an app. User edits
    /// to other `app_meta` columns are left alone.
    pub fn remember_app_name(&self, app_id: &AppId, display_name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_meta (app_id, display_name) VALUES (?1, ?2)
             ON CONFLICT (app_id) DO UPDATE SET display_name = excluded.display_name
             WHERE display_name IS NOT excluded.display_name",
            params![app_id.as_str(), display_name],
        )?;
        Ok(())
    }

    /// The remembered display name for an app, if any.
    pub fn app_name(&self, app_id: &AppId) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT display_name FROM app_meta WHERE app_id = ?1",
                [app_id.as_str()],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    /// Marks an app as "Don't track this app" or tracks it again. Spans
    /// already stored are kept.
    pub fn set_excluded(&self, app_id: &AppId, excluded: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_meta (app_id, excluded) VALUES (?1, ?2)
             ON CONFLICT (app_id) DO UPDATE SET excluded = excluded.excluded",
            params![app_id.as_str(), excluded],
        )?;
        Ok(())
    }

    /// Whether the user chose not to track `app_id`.
    pub fn is_excluded(&self, app_id: &AppId) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT excluded FROM app_meta WHERE app_id = ?1",
                [app_id.as_str()],
                |row| row.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    /// Sets the category the user chose for an app, or with `None` returns
    /// it to the automatic guess.
    pub fn set_app_category(&self, app_id: &AppId, category: Option<Category>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_meta (app_id, category) VALUES (?1, ?2)
             ON CONFLICT (app_id) DO UPDATE SET category = excluded.category",
            params![app_id.as_str(), category.map(Category::as_str)],
        )?;
        Ok(())
    }

    /// Every category the user chose. Unknown stored keys are skipped, so a
    /// database from a newer version with more categories still opens.
    pub fn category_overrides(&self) -> Result<HashMap<AppId, Category>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT app_id, category FROM app_meta WHERE category IS NOT NULL")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut overrides = HashMap::new();
        for row in rows {
            let (app_id, key) = row?;
            if let Some(category) = Category::parse(&key) {
                overrides.insert(AppId::new(app_id), category);
            }
        }
        Ok(overrides)
    }

    /// Apps worth listing on the Categories screen: every app with a name or
    /// a category on record, plus apps with usage ending after `since`,
    /// sorted by ID. Excluded apps are included; they keep their history.
    pub fn known_apps(&self, since: Timestamp) -> Result<Vec<AppId>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT app_id FROM app_meta
             WHERE display_name IS NOT NULL OR category IS NOT NULL
             UNION
             SELECT DISTINCT app_id FROM events WHERE end_ts > ?1
             ORDER BY app_id",
        )?;
        let rows = stmt.query_map([ms(since)], |row| Ok(AppId::new(row.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Apps the user chose not to track.
    pub fn excluded_apps(&self) -> Result<HashSet<AppId>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT app_id FROM app_meta WHERE excluded = 1")?;
        let rows = stmt.query_map([], |row| Ok(AppId::new(row.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Stores several settings in one transaction.
    pub fn set_settings(&mut self, pairs: &[(&str, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (key, value) in pairs {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Deletes spans that ended before `cutoff` and returns how many. A span
    /// that runs past `cutoff` is kept whole.
    pub fn delete_ended_before(&self, cutoff: Timestamp) -> Result<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM events WHERE end_ts < ?1", [ms(cutoff)])?)
    }

    /// Erases all usage history in one transaction, forgetting any open
    /// spans, so nothing buffered can write erased time back.
    ///
    /// Settings, the calendar, the "Don't track this app" list and chosen
    /// categories are kept, along with the names of those apps so they still
    /// show by name. With `reset_settings` those go too, except the settings
    /// in `keep`.
    pub fn delete_all(&mut self, reset_settings: bool, keep: &[&str]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM events", [])?;
        if reset_settings {
            tx.execute("DELETE FROM app_meta", [])?;
            tx.execute("DELETE FROM calendar_config", [])?;
            let mut stmt = tx.prepare("SELECT key FROM settings")?;
            let stored = stmt
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            for key in stored.iter().filter(|k| !keep.contains(&k.as_str())) {
                tx.execute("DELETE FROM settings WHERE key = ?1", [key])?;
            }
        } else {
            tx.execute(
                "DELETE FROM app_meta WHERE excluded = 0 AND category IS NULL",
                [],
            )?;
        }
        tx.commit()?;
        self.open_rows.clear();
        Ok(())
    }

    /// Rewrites the database file so deleted rows no longer linger in free
    /// pages or the write-ahead log.
    pub fn compact(&self) -> Result<()> {
        self.conn.execute_batch("VACUUM")?;
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let latest = MIGRATIONS.len() as i64;
    if version > latest {
        return Err(StorageError::TooNew(version));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// A stored row before its values are checked.
type RawSpan = (i64, i64, String, String, Option<String>, Option<String>);

fn span_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawSpan> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

impl TryFrom<RawSpan> for Span {
    type Error = StorageError;

    fn try_from((start, end, app_id, kind, reason, title): RawSpan) -> Result<Self> {
        Ok(Span {
            start: from_ms(start)?,
            end: from_ms(end)?,
            app_id: AppId::new(app_id),
            kind: EventKind::parse(&kind)
                .ok_or_else(|| StorageError::Corrupt(format!("event kind {kind:?}")))?,
            reason: reason
                .map(|r| {
                    Reason::parse(&r).ok_or_else(|| StorageError::Corrupt(format!("reason {r:?}")))
                })
                .transpose()?,
            title,
        })
    }
}

fn insert_span(tx: &Transaction<'_>, span: &Span) -> Result<i64> {
    tx.execute(
        "INSERT INTO events (start_ts, end_ts, app_id, kind, reason, title)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            ms(span.start),
            ms(span.end),
            span.app_id.as_str(),
            span.kind.as_str(),
            span.reason.map(Reason::as_str),
            span.title,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

fn set_end(tx: &Transaction<'_>, id: i64, end: Timestamp) -> Result<()> {
    tx.execute(
        "UPDATE events SET end_ts = MAX(start_ts, ?2) WHERE id = ?1",
        params![id, ms(end)],
    )?;
    Ok(())
}

fn ms(ts: Timestamp) -> i64 {
    ts.as_millisecond()
}

fn from_ms(value: i64) -> Result<Timestamp> {
    Timestamp::from_millisecond(value)
        .map_err(|_| StorageError::Corrupt(format!("timestamp {value}")))
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    use std::fs::{OpenOptions, Permissions};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    // Create the file with 0600 before SQLite opens it, and tighten an
    // existing file too. SQLite gives the -wal and -shm files the same mode.
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> std::io::Result<()> {
    // The per-user data folder already limits access on Windows.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::CalendarConfig;
    use crate::model::{Focus, Reason};
    use crate::sessionizer::{Input, Sessionizer, SessionizerConfig};
    use jiff::civil::{Weekday, date};
    use jiff::tz::TimeZone;

    fn kolkata(y: i16, mo: i8, d: i8, h: i8, mi: i8) -> Timestamp {
        TimeZone::get("Asia/Kolkata")
            .unwrap()
            .to_timestamp(date(y, mo, d).at(h, mi, 0, 0))
            .unwrap()
    }

    fn mins(m: i64) -> SignedDuration {
        SignedDuration::from_mins(m)
    }

    fn focus(app: &str) -> Input {
        Input::Focus(Some(Focus::app(AppId::new(app))))
    }

    /// A unique scratch file under the system temp dir, removed on drop.
    struct TempDb(std::path::PathBuf);

    impl TempDb {
        fn new(name: &str) -> Self {
            let nanos = Timestamp::now().as_nanosecond();
            let dir = std::env::temp_dir().join(format!("pcw-test-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir.join(name))
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn session_splits_across_day_start() {
        let mut db = Storage::open_in_memory().unwrap();
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let start = kolkata(2026, 11, 25, 3, 30);
        let mut ops = s.handle(start, focus("code"));
        let mut now = start;
        while now < start + mins(60) {
            now += SignedDuration::from_secs(5);
            ops.extend(s.handle(now, Input::Tick));
        }
        ops.extend(s.finish(now));
        db.apply(&ops).unwrap();

        let cal = Calendar::new(CalendarConfig::new("Asia/Kolkata", 240, Weekday::Monday).unwrap());
        let before = cal.day_range(date(2026, 11, 24));
        let after = cal.day_range(date(2026, 11, 25));
        assert_eq!(
            db.foreground_total(before.start, before.end).unwrap(),
            mins(30)
        );
        assert_eq!(
            db.foreground_total(after.start, after.end).unwrap(),
            mins(30)
        );
        assert_eq!(db.spans(before.start, after.end).unwrap().len(), 1);
    }

    #[test]
    fn per_app_totals_are_sorted_and_clipped() {
        let mut db = Storage::open_in_memory().unwrap();
        let mut s = Sessionizer::new(SessionizerConfig {
            max_gap: SignedDuration::MAX,
            ..SessionizerConfig::default()
        });
        let t0 = kolkata(2026, 11, 25, 10, 0);
        let mut ops = s.handle(t0, focus("firefox"));
        ops.extend(s.handle(t0 + mins(40), focus("code")));
        ops.extend(s.handle(t0 + mins(50), focus("firefox")));
        ops.extend(s.finish(t0 + mins(60)));
        db.apply(&ops).unwrap();

        let usage = db.foreground_by_app(t0, t0 + mins(60)).unwrap();
        assert_eq!(
            usage,
            [
                AppUsage {
                    app_id: AppId::new("firefox"),
                    duration: mins(50)
                },
                AppUsage {
                    app_id: AppId::new("code"),
                    duration: mins(10)
                },
            ]
        );
        let clipped = db.foreground_by_app(t0 + mins(30), t0 + mins(45)).unwrap();
        assert_eq!(clipped[0].duration, mins(10));
        assert_eq!(clipped[1].duration, mins(5));
    }

    #[test]
    fn spans_round_trip_all_fields() {
        let mut db = Storage::open_in_memory().unwrap();
        let t0 = kolkata(2026, 11, 25, 10, 0);
        let span = Span {
            start: t0,
            end: t0,
            app_id: AppId::new("org.gnome.Music"),
            kind: EventKind::Background,
            reason: Some(Reason::Audio),
            title: Some("Song".into()),
        };
        let key = SpanKey(7);
        db.apply(&[
            SpanOp::Open {
                key,
                span: span.clone(),
            },
            SpanOp::Close {
                key,
                end: t0 + mins(3),
            },
        ])
        .unwrap();
        let stored = db.spans(t0, t0 + mins(10)).unwrap();
        assert_eq!(
            stored,
            [Span {
                end: t0 + mins(3),
                ..span
            }]
        );
        assert!(matches!(
            db.apply(&[SpanOp::Extend { key, end: t0 }]),
            Err(StorageError::UnknownSpan(_))
        ));
    }

    #[test]
    fn crash_leaves_span_at_last_flush() {
        let tmp = TempDb::new("crash.db");
        let t0 = kolkata(2026, 11, 25, 10, 0);
        {
            let mut db = Storage::open(&tmp.0).unwrap();
            let mut s = Sessionizer::new(SessionizerConfig::default());
            let mut now = t0;
            db.apply(&s.handle(now, focus("code"))).unwrap();
            // Run for 75 s, then "crash" without finish(): flushes at 30 and 60.
            for _ in 0..15 {
                now += SignedDuration::from_secs(5);
                db.apply(&s.handle(now, Input::Tick)).unwrap();
            }
        }
        let db = Storage::open(&tmp.0).unwrap();
        let spans = db.spans(t0, t0 + mins(120)).unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].end, t0 + SignedDuration::from_secs(60));
        assert_eq!(
            db.foreground_total(t0, t0 + mins(120)).unwrap(),
            SignedDuration::from_secs(60)
        );
    }

    #[cfg(unix)]
    #[test]
    fn database_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDb::new("private.db");
        Storage::open(&tmp.0).unwrap();
        let mode = std::fs::metadata(&tmp.0).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn calendar_and_settings_persist() {
        let tmp = TempDb::new("cal.db");
        let k = "Asia/Kolkata";
        let mut cal = Calendar::new(CalendarConfig::new(k, 240, Weekday::Monday).unwrap());
        cal.schedule_change(
            kolkata(2026, 11, 25, 12, 0),
            CalendarConfig::new(k, 360, Weekday::Monday).unwrap(),
        );
        {
            let mut db = Storage::open(&tmp.0).unwrap();
            assert!(db.load_calendar().unwrap().is_none());
            db.save_calendar(&cal).unwrap();
            db.set_setting("idle_threshold_secs", "300").unwrap();
            db.set_setting("idle_threshold_secs", "600").unwrap();
        }
        let db = Storage::open(&tmp.0).unwrap();
        let loaded = db.load_calendar().unwrap().unwrap();
        let monday = date(2026, 11, 30);
        assert_eq!(loaded.day_range(monday), cal.day_range(monday));
        assert_eq!(
            db.setting("idle_threshold_secs").unwrap().as_deref(),
            Some("600")
        );
        assert_eq!(db.setting("missing").unwrap(), None);
    }

    #[test]
    fn app_names_are_remembered_and_updated() {
        let db = Storage::open_in_memory().unwrap();
        let app = AppId::new("firefox");
        assert_eq!(db.app_name(&app).unwrap(), None);
        db.remember_app_name(&app, "Firefox").unwrap();
        db.remember_app_name(&app, "Firefox Web Browser").unwrap();
        assert_eq!(
            db.app_name(&app).unwrap().as_deref(),
            Some("Firefox Web Browser")
        );
    }

    #[test]
    fn background_usage_per_app_with_reasons() {
        use crate::background::{BackgroundConfig, BackgroundSessionizer};
        use std::collections::BTreeMap;

        let mut db = Storage::open_in_memory().unwrap();
        let mut fg = Sessionizer::new(SessionizerConfig::default());
        let mut bg = BackgroundSessionizer::new(BackgroundConfig::default());
        let t0 = kolkata(2026, 11, 25, 10, 0);
        let both: BTreeMap<AppId, Reason> = [
            (AppId::new("music"), Reason::Audio),
            (AppId::new("terminal"), Reason::Cpu),
        ]
        .into();
        let browser_audio: BTreeMap<AppId, Reason> =
            [(AppId::new("browser"), Reason::Audio)].into();
        let browser_cpu: BTreeMap<AppId, Reason> = [(AppId::new("browser"), Reason::Cpu)].into();

        // Both sessionizers write through one storage at the same time.
        let mut ops = fg.handle(t0, focus("code"));
        let mut now = t0;
        for i in 0..=120 {
            now = t0 + SignedDuration::from_secs(i * 5);
            ops.extend(fg.handle(now, Input::Tick));
            let active = match i {
                0..=60 => &both,
                61..=90 => &browser_audio,
                _ => &browser_cpu,
            };
            ops.extend(bg.sample(now, active));
        }
        ops.extend(fg.finish(now));
        ops.extend(bg.finish());
        db.apply(&ops).unwrap();

        let usage = db.background_by_app(t0, t0 + mins(60)).unwrap();
        assert_eq!(
            usage,
            [
                BackgroundUsage {
                    app_id: AppId::new("browser"),
                    duration: mins(5),
                    reasons: vec![Reason::Audio, Reason::Cpu],
                },
                BackgroundUsage {
                    app_id: AppId::new("music"),
                    duration: mins(5),
                    reasons: vec![Reason::Audio],
                },
                BackgroundUsage {
                    app_id: AppId::new("terminal"),
                    duration: mins(5),
                    reasons: vec![Reason::Cpu],
                },
            ]
        );
        assert_eq!(db.foreground_total(t0, t0 + mins(60)).unwrap(), mins(10));
    }

    #[test]
    fn excluded_apps_round_trip() {
        let db = Storage::open_in_memory().unwrap();
        let terminal = AppId::new("org.gnome.Ptyxis");
        db.remember_app_name(&terminal, "Terminal").unwrap();
        db.set_excluded(&terminal, true).unwrap();
        db.set_excluded(&AppId::new("never-seen"), true).unwrap();
        assert_eq!(
            db.excluded_apps().unwrap(),
            [terminal.clone(), AppId::new("never-seen")].into()
        );
        assert_eq!(db.app_name(&terminal).unwrap().as_deref(), Some("Terminal"));
        db.set_excluded(&terminal, false).unwrap();
        assert_eq!(
            db.excluded_apps().unwrap(),
            [AppId::new("never-seen")].into()
        );
    }

    #[test]
    fn categories_and_exclusion_are_stored_per_app() {
        let db = Storage::open_in_memory().unwrap();
        let code = AppId::new("code");
        assert!(!db.is_excluded(&code).unwrap());
        db.remember_app_name(&code, "Code").unwrap();
        db.set_app_category(&code, Some(Category::Productive))
            .unwrap();
        db.set_app_category(&AppId::new("new"), Some(Category::Social))
            .unwrap();
        db.set_excluded(&code, true).unwrap();
        assert!(db.is_excluded(&code).unwrap());
        assert_eq!(
            db.category_overrides().unwrap(),
            [
                (code.clone(), Category::Productive),
                (AppId::new("new"), Category::Social)
            ]
            .into()
        );
        assert_eq!(db.app_name(&code).unwrap().as_deref(), Some("Code"));

        db.set_app_category(&code, None).unwrap();
        db.conn
            .execute(
                "UPDATE app_meta SET category = 'future' WHERE app_id = 'new'",
                [],
            )
            .unwrap();
        assert!(db.category_overrides().unwrap().is_empty());
        assert!(
            db.is_excluded(&code).unwrap(),
            "clearing the category keeps the flag"
        );
    }

    #[test]
    fn known_apps_include_named_and_recently_used_apps() {
        let mut db = Storage::open_in_memory().unwrap();
        let t0 = kolkata(2026, 11, 25, 10, 0);
        db.remember_app_name(&AppId::new("named"), "Named").unwrap();
        db.set_excluded(&AppId::new("flag-only"), true).unwrap();
        let ops: Vec<SpanOp> = [("old", t0 - mins(600)), ("music", t0)]
            .into_iter()
            .enumerate()
            .flat_map(|(i, (app, start))| {
                let key = SpanKey(i as u64);
                [
                    SpanOp::Open {
                        key,
                        span: Span {
                            start,
                            end: start,
                            app_id: AppId::new(app),
                            kind: EventKind::Background,
                            reason: Some(Reason::Audio),
                            title: None,
                        },
                    },
                    SpanOp::Close {
                        key,
                        end: start + mins(5),
                    },
                ]
            })
            .collect();
        db.apply(&ops).unwrap();
        assert_eq!(
            db.known_apps(t0 - mins(60)).unwrap(),
            [AppId::new("music"), AppId::new("named")]
        );
    }

    #[test]
    fn rejects_newer_schema() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(Storage::init(conn), Err(StorageError::TooNew(99))));
    }

    fn span(app: &str, start: Timestamp, end: Timestamp) -> Span {
        Span {
            start,
            end,
            app_id: AppId::new(app),
            kind: EventKind::Foreground,
            reason: None,
            title: None,
        }
    }

    #[test]
    fn retention_deletes_only_spans_that_ended_before_the_cutoff() {
        let mut db = Storage::open_in_memory().unwrap();
        let now = kolkata(2026, 11, 26, 12, 0);
        let day = SignedDuration::from_hours(24);
        let ops: Vec<SpanOp> = [
            span("old", now - day * 91, now - day * 91 + mins(30)),
            span("edge", now - day * 90 - mins(10), now - day * 90 + mins(10)),
            span("new", now - day, now - day + mins(5)),
        ]
        .into_iter()
        .enumerate()
        .flat_map(|(i, span)| {
            let key = SpanKey(i as u64);
            let end = span.end;
            [SpanOp::Open { key, span }, SpanOp::Close { key, end }]
        })
        .collect();
        db.apply(&ops).unwrap();

        assert_eq!(db.delete_ended_before(now - day * 90).unwrap(), 1);
        let left: Vec<String> = db
            .spans(Timestamp::MIN, Timestamp::MAX)
            .unwrap()
            .into_iter()
            .map(|s| s.app_id.to_string())
            .collect();
        assert_eq!(left, ["edge", "new"]);
    }

    #[test]
    fn delete_all_keeps_settings_and_the_dont_track_list() {
        let t0 = kolkata(2026, 11, 26, 10, 0);
        let mut db = Storage::open_in_memory().unwrap();
        let mut s = Sessionizer::new(SessionizerConfig::default());
        db.apply(&s.handle(t0, focus("code"))).unwrap();
        db.remember_app_name(&AppId::new("code"), "VS Code")
            .unwrap();
        db.remember_app_name(&AppId::new("chat"), "Chat").unwrap();
        db.set_excluded(&AppId::new("chat"), true).unwrap();
        db.remember_app_name(&AppId::new("game"), "Game").unwrap();
        db.set_app_category(&AppId::new("game"), Some(Category::Entertainment))
            .unwrap();
        db.set_setting("theme", "dark").unwrap();
        db.calendar_or_default().unwrap();

        db.delete_all(false, &[]).unwrap();
        assert!(db.spans(Timestamp::MIN, Timestamp::MAX).unwrap().is_empty());
        assert_eq!(db.app_name(&AppId::new("code")).unwrap(), None);
        assert!(db.is_excluded(&AppId::new("chat")).unwrap());
        assert_eq!(
            db.app_name(&AppId::new("chat")).unwrap().as_deref(),
            Some("Chat")
        );
        assert_eq!(
            db.category_overrides().unwrap().get(&AppId::new("game")),
            Some(&Category::Entertainment)
        );
        assert_eq!(db.setting("theme").unwrap().as_deref(), Some("dark"));
        assert!(db.load_calendar().unwrap().is_some());

        // The open span was forgotten: extending it is an error, so the
        // tracker resets its sessionizer too, and a new span starts cleanly.
        assert!(matches!(
            db.apply(&s.handle(t0 + mins(1), Input::Tick)),
            Err(StorageError::UnknownSpan(_))
        ));
        let mut fresh = Sessionizer::new(SessionizerConfig::default());
        db.apply(&fresh.handle(t0 + mins(2), focus("code")))
            .unwrap();
        db.apply(&fresh.finish(t0 + mins(3))).unwrap();
        assert_eq!(
            db.foreground_total(Timestamp::MIN, Timestamp::MAX).unwrap(),
            mins(1)
        );
        db.compact().unwrap();
    }

    #[test]
    fn delete_all_can_reset_settings_but_keep_some() {
        let mut db = Storage::open_in_memory().unwrap();
        db.set_excluded(&AppId::new("chat"), true).unwrap();
        db.set_setting("theme", "dark").unwrap();
        db.set_setting("onboarded", "true").unwrap();
        db.calendar_or_default().unwrap();

        db.delete_all(true, &["onboarded"]).unwrap();
        assert!(!db.is_excluded(&AppId::new("chat")).unwrap());
        assert_eq!(db.setting("theme").unwrap(), None);
        assert_eq!(db.setting("onboarded").unwrap().as_deref(), Some("true"));
        assert!(db.load_calendar().unwrap().is_none());
    }
}
