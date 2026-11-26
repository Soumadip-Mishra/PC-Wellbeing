//! Background time: apps that keep working while you look at something else.
//!
//! Every [`BackgroundConfig::sample_interval`] the platform reports each app's
//! CPU use and which apps play audio. [`active_apps`] decides which apps count
//! for that sample, and [`BackgroundSessionizer`] turns the decisions into
//! spans, the same way the foreground sessionizer does for focus.
//!
//! An app counts when it is not the app currently counting as foreground and
//! it plays audio or its processes together use more than the CPU threshold.
//! Nothing counts while the screen is locked. Each app counts once per sample
//! however many of its processes are busy, and apps are never summed together.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use jiff::{SignedDuration, Timestamp};

use crate::model::{AppId, EventKind, Reason, Span};
use crate::sessionizer::{SpanKey, SpanOp};

/// Default CPU threshold, in percent of one core. Calibrated from a day of
/// idle samples: idle Electron apps and Docker Desktop stay under 5%.
pub const DEFAULT_CPU_THRESHOLD: f64 = 5.0;

/// First key used for background spans. Foreground spans count up from 0, so
/// both sessionizers can share one [`crate::storage::Storage`].
const KEY_BASE: u64 = 1 << 63;

/// One sample of what every app was doing in the background.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    /// CPU use since the previous sample per app, in percent of one core
    /// (a busy single-threaded process reads about 100).
    pub cpu: BTreeMap<AppId, f64>,
    /// Apps with at least one audio stream playing right now.
    pub audio: BTreeSet<AppId>,
}

/// Everything besides the activity itself that decides what counts.
#[derive(Clone, Copy, Debug)]
pub struct Rules<'a> {
    /// CPU threshold in percent of one core.
    pub cpu_threshold: f64,
    /// The app currently counting as foreground; its time is already counted.
    pub foreground: Option<&'a AppId>,
    pub locked: bool,
    /// Apps the user chose not to track.
    pub excluded: &'a HashSet<AppId>,
}

/// The apps that count as active in the background for one sample, with the
/// reason shown in the UI. Audio wins over CPU when an app does both.
pub fn active_apps(activity: &Activity, rules: &Rules<'_>) -> BTreeMap<AppId, Reason> {
    if rules.locked {
        return BTreeMap::new();
    }
    let busy = activity
        .cpu
        .iter()
        .filter(|(_, percent)| **percent > rules.cpu_threshold)
        .map(|(app, _)| (app, Reason::Cpu));
    let playing = activity.audio.iter().map(|app| (app, Reason::Audio));

    let mut active = BTreeMap::new();
    for (app, reason) in busy.chain(playing) {
        let counts = Some(app) != rules.foreground
            && !rules.excluded.contains(app)
            && !app.is_system()
            && app != &AppId::unknown();
        if counts {
            // Audio comes second, so it overwrites CPU.
            active.insert(app.clone(), reason);
        }
    }
    active
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundConfig {
    /// How often the platform is sampled.
    pub sample_interval: SignedDuration,
    /// How often an open span's end is written to storage.
    pub flush_interval: SignedDuration,
    /// Two samples further apart than this mean the machine was suspended or
    /// the tracker was frozen, so the time between them is not credited.
    pub max_gap: SignedDuration,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            sample_interval: SignedDuration::from_secs(5),
            flush_interval: SignedDuration::from_secs(30),
            max_gap: SignedDuration::from_secs(15),
        }
    }
}

#[derive(Clone, Debug)]
struct OpenSpan {
    key: SpanKey,
    reason: Reason,
    end: Timestamp,
    last_flush: Timestamp,
}

/// Turns per-sample decisions into background spans.
///
/// A sample at time `t` covers the interval since the previous sample, so an
/// app active at `t` is credited from the previous sample to `t`. An app that
/// stops being active keeps the time up to the last sample where it was.
#[derive(Clone, Debug)]
pub struct BackgroundSessionizer {
    config: BackgroundConfig,
    open: BTreeMap<AppId, OpenSpan>,
    last_sample: Option<Timestamp>,
    next_key: u64,
}

impl BackgroundSessionizer {
    pub fn new(config: BackgroundConfig) -> Self {
        Self {
            config,
            open: BTreeMap::new(),
            last_sample: None,
            next_key: KEY_BASE,
        }
    }

    pub fn config(&self) -> &BackgroundConfig {
        &self.config
    }

    /// Apps with an open background span and their current reason.
    pub fn current(&self) -> impl Iterator<Item = (&AppId, Reason)> {
        self.open.iter().map(|(app, open)| (app, open.reason))
    }

    /// Records one sample taken at `now` and returns the storage ops.
    pub fn sample(&mut self, now: Timestamp, active: &BTreeMap<AppId, Reason>) -> Vec<SpanOp> {
        let mut ops = Vec::new();
        let previous = self.last_sample.replace(now);
        let since = match previous {
            Some(prev) if now > prev && now.duration_since(prev) <= self.config.max_gap => prev,
            // First sample, a suspend, or the clock stepped back: credit
            // nothing and start over from `now`.
            _ => {
                self.close_all(&mut ops);
                return ops;
            }
        };

        let stopped: Vec<AppId> = self
            .open
            .iter()
            .filter(|(app, open)| active.get(*app) != Some(&open.reason))
            .map(|(app, _)| app.clone())
            .collect();
        for app in stopped {
            if let Some(open) = self.open.remove(&app) {
                ops.push(SpanOp::Close {
                    key: open.key,
                    end: open.end,
                });
            }
        }

        for (app, &reason) in active {
            match self.open.get_mut(app) {
                Some(open) => {
                    open.end = now;
                    if now.duration_since(open.last_flush) >= self.config.flush_interval {
                        open.last_flush = now;
                        ops.push(SpanOp::Extend {
                            key: open.key,
                            end: now,
                        });
                    }
                }
                None => {
                    let key = SpanKey(self.next_key);
                    self.next_key += 1;
                    ops.push(SpanOp::Open {
                        key,
                        span: Span {
                            start: since,
                            end: now,
                            app_id: app.clone(),
                            kind: EventKind::Background,
                            reason: Some(reason),
                            title: None,
                        },
                    });
                    self.open.insert(
                        app.clone(),
                        OpenSpan {
                            key,
                            reason,
                            end: now,
                            last_flush: now,
                        },
                    );
                }
            }
        }
        ops
    }

    /// Closes every open span at its last sample, for example before the
    /// tracker quits or when tracking is paused.
    pub fn finish(&mut self) -> Vec<SpanOp> {
        let mut ops = Vec::new();
        self.close_all(&mut ops);
        self.last_sample = None;
        ops
    }

    fn close_all(&mut self, ops: &mut Vec<SpanOp>) {
        for (_, open) in std::mem::take(&mut self.open) {
            ops.push(SpanOp::Close {
                key: open.key,
                end: open.end,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(secs: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + secs).unwrap()
    }

    fn app(id: &str) -> AppId {
        AppId::new(id)
    }

    fn activity(cpu: &[(&str, f64)], audio: &[&str]) -> Activity {
        Activity {
            cpu: cpu.iter().map(|(id, p)| (app(id), *p)).collect(),
            audio: audio.iter().map(|id| app(id)).collect(),
        }
    }

    fn rules<'a>(foreground: Option<&'a AppId>, excluded: &'a HashSet<AppId>) -> Rules<'a> {
        Rules {
            cpu_threshold: DEFAULT_CPU_THRESHOLD,
            foreground,
            locked: false,
            excluded,
        }
    }

    fn active(pairs: &[(&str, Reason)]) -> BTreeMap<AppId, Reason> {
        pairs.iter().map(|(id, r)| (app(id), *r)).collect()
    }

    /// Replays ops like storage and returns finished spans as
    /// `(app, reason, start_secs, end_secs)`, in close order.
    fn replay(ops: &[SpanOp]) -> Vec<(String, Reason, i64, i64)> {
        let secs = |ts: Timestamp| ts.duration_since(t(0)).as_secs();
        let mut open: Vec<(SpanKey, Span)> = Vec::new();
        let mut done = Vec::new();
        for op in ops {
            match op {
                SpanOp::Open { key, span } => open.push((*key, span.clone())),
                SpanOp::Extend { key, end } => {
                    open.iter_mut().find(|(k, _)| k == key).unwrap().1.end = *end;
                }
                SpanOp::Close { key, end } => {
                    let idx = open.iter().position(|(k, _)| k == key).unwrap();
                    let (_, span) = open.remove(idx);
                    assert!(*end >= span.end, "a close never moves the end back");
                    done.push((
                        span.app_id.to_string(),
                        span.reason.unwrap(),
                        secs(span.start),
                        secs(*end),
                    ));
                }
            }
        }
        assert!(open.is_empty(), "spans left open: {open:?}");
        done
    }

    /// Feeds one decision per 5 s sample starting at t=0, then finishes.
    fn run(samples: &[BTreeMap<AppId, Reason>]) -> Vec<SpanOp> {
        let mut s = BackgroundSessionizer::new(BackgroundConfig::default());
        let mut ops: Vec<SpanOp> = samples
            .iter()
            .enumerate()
            .flat_map(|(i, a)| s.sample(t(i as i64 * 5), a))
            .collect();
        ops.extend(s.finish());
        ops
    }

    #[test]
    fn audio_beats_cpu_and_threshold_is_exclusive() {
        let none = HashSet::new();
        let a = activity(
            &[("player", 30.0), ("idle-tray", 5.0), ("compiler", 5.5)],
            &["player"],
        );
        assert_eq!(
            active_apps(&a, &rules(None, &none)),
            active(&[("compiler", Reason::Cpu), ("player", Reason::Audio)])
        );
    }

    #[test]
    fn foreground_excluded_system_and_locked_never_count() {
        let terminal = app("org.gnome.Ptyxis");
        let excluded: HashSet<AppId> = [app("secret")].into();
        let a = activity(
            &[
                ("org.gnome.Ptyxis", 90.0),
                ("secret", 50.0),
                (AppId::SYSTEM, 50.0),
                (AppId::UNKNOWN, 50.0),
            ],
            &["music"],
        );
        let r = rules(Some(&terminal), &excluded);
        assert_eq!(active_apps(&a, &r), active(&[("music", Reason::Audio)]));
        let locked = Rules { locked: true, ..r };
        assert!(active_apps(&a, &locked).is_empty());
    }

    #[test]
    fn overlapping_apps_each_get_their_own_time() {
        // Music and a compiler overlap for 10 min of 5 s samples.
        let both = active(&[("music", Reason::Audio), ("terminal", Reason::Cpu)]);
        let samples = vec![both; 121];
        assert_eq!(
            replay(&run(&samples)),
            vec![
                ("music".into(), Reason::Audio, 0, 600),
                ("terminal".into(), Reason::Cpu, 0, 600),
            ]
        );
    }

    #[test]
    fn credits_the_interval_before_each_active_sample() {
        let on = active(&[("music", Reason::Audio)]);
        let off = BTreeMap::new();
        // Active at samples 1 and 2 (t=5, t=10): credited from t=0 to t=10.
        let ops = run(&[off.clone(), on.clone(), on, off]);
        assert_eq!(replay(&ops), vec![("music".into(), Reason::Audio, 0, 10)]);
    }

    #[test]
    fn reason_change_splits_the_span() {
        let cpu = active(&[("browser", Reason::Cpu)]);
        let audio = active(&[("browser", Reason::Audio)]);
        let ops = run(&[cpu.clone(), cpu, audio.clone(), audio]);
        assert_eq!(
            replay(&ops),
            vec![
                ("browser".into(), Reason::Cpu, 0, 5),
                ("browser".into(), Reason::Audio, 5, 15),
            ]
        );
    }

    #[test]
    fn suspend_gap_is_not_credited() {
        let mut s = BackgroundSessionizer::new(BackgroundConfig::default());
        let on = active(&[("music", Reason::Audio)]);
        let mut ops = Vec::new();
        for secs in [0, 5, 10, 610, 615] {
            ops.extend(s.sample(t(secs), &on));
        }
        ops.extend(s.finish());
        assert_eq!(
            replay(&ops),
            vec![
                ("music".into(), Reason::Audio, 0, 10),
                ("music".into(), Reason::Audio, 610, 615),
            ]
        );
    }

    #[test]
    fn clock_stepping_back_credits_nothing() {
        let mut s = BackgroundSessionizer::new(BackgroundConfig::default());
        let on = active(&[("music", Reason::Audio)]);
        let mut ops = Vec::new();
        for secs in [100, 105, 50, 55] {
            ops.extend(s.sample(t(secs), &on));
        }
        ops.extend(s.finish());
        assert_eq!(
            replay(&ops),
            vec![
                ("music".into(), Reason::Audio, 100, 105),
                ("music".into(), Reason::Audio, 50, 55),
            ]
        );
    }

    #[test]
    fn flushes_every_30_seconds() {
        let on = active(&[("music", Reason::Audio)]);
        let ops = run(&vec![on; 14]);
        let extends: Vec<i64> = ops
            .iter()
            .filter_map(|op| match op {
                SpanOp::Extend { end, .. } => Some(end.duration_since(t(0)).as_secs()),
                _ => None,
            })
            .collect();
        assert_eq!(extends, vec![35, 65]);
    }

    #[test]
    fn keys_do_not_collide_with_foreground_keys() {
        let mut s = BackgroundSessionizer::new(BackgroundConfig::default());
        let on = active(&[("music", Reason::Audio)]);
        s.sample(t(0), &on);
        let ops = s.sample(t(5), &on);
        let SpanOp::Open { key, .. } = &ops[0] else {
            panic!("expected an open, got {ops:?}");
        };
        assert!(key.0 >= KEY_BASE);
    }
}
