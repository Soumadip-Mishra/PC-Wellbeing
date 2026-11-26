//! Turns a stream of focus, idle and lock observations into foreground spans.
//!
//! The sessionizer is a pure state machine: platform backends feed it
//! [`Input`]s stamped with the current time, and it answers with [`SpanOp`]s
//! that the storage layer applies. It never reads the clock itself, so tests
//! drive it with a fake clock.
//!
//! Foreground time counts while a window is focused, the screen is unlocked,
//! and the user either gave input within the idle threshold or the focused app
//! keeps the session active (audio playback or an idle inhibitor, so watching
//! a movie counts).
//!
//! Crash safety: an open span's end is pushed to storage every
//! [`SessionizerConfig::flush_interval`], so after a crash or kill the stored
//! span ends at its last flush and never includes time after the crash.

use jiff::{SignedDuration, Timestamp};

use crate::model::{EventKind, Focus, Span};

/// Identifies an open span between [`SpanOp::Open`] and its later ops.
///
/// The foreground sessionizer counts keys up from 0 and the background one
/// from 2^63, so one storage can apply ops from both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpanKey(pub u64);

/// A change for the storage layer to apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpanOp {
    /// Insert a new span. Foreground spans open with `span.end == span.start`;
    /// background spans open already covering the sample that started them.
    Open { key: SpanKey, span: Span },
    /// Move the open span's end forward; it is still running.
    Extend { key: SpanKey, end: Timestamp },
    /// Set the span's final end; the key is not used again.
    Close { key: SpanKey, end: Timestamp },
}

/// An observation from a platform backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// The focused window changed. `None` means no user window has focus.
    Focus(Option<Focus>),
    /// The user crossed the idle threshold (`true`) or gave input again.
    Idle(bool),
    /// The screen was locked or unlocked.
    Locked(bool),
    /// The focused app started or stopped keeping the session active by
    /// playing audio or holding an idle inhibitor.
    KeepAwake(bool),
    /// A periodic heartbeat with no new information.
    Tick,
}

/// Everything a polling backend reports at once.
///
/// Idle comes only from the platform's idle monitor: a focus change is not
/// treated as input, because a window can grab focus while the user is away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observed {
    pub focus: Option<Focus>,
    pub idle: bool,
    pub locked: bool,
    pub keep_awake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionizerConfig {
    /// How often an open span's end is written to storage.
    pub flush_interval: SignedDuration,
    /// A silence longer than this between inputs means the machine was
    /// suspended or the tracker was frozen; the span ends at the last input.
    pub max_gap: SignedDuration,
    /// Keep window titles. When off, titles are dropped before they reach
    /// storage and a title change does not split a span.
    pub record_titles: bool,
}

impl Default for SessionizerConfig {
    fn default() -> Self {
        Self {
            flush_interval: SignedDuration::from_secs(30),
            max_gap: SignedDuration::from_secs(60),
            record_titles: false,
        }
    }
}

#[derive(Clone, Debug)]
struct OpenSpan {
    key: SpanKey,
    focus: Focus,
    last_flush: Timestamp,
}

#[derive(Clone, Debug)]
pub struct Sessionizer {
    config: SessionizerConfig,
    focus: Option<Focus>,
    idle: bool,
    locked: bool,
    keep_awake: bool,
    open: Option<OpenSpan>,
    last_seen: Option<Timestamp>,
    next_key: u64,
}

impl Sessionizer {
    pub fn new(config: SessionizerConfig) -> Self {
        Self {
            config,
            focus: None,
            idle: false,
            locked: false,
            keep_awake: false,
            open: None,
            last_seen: None,
            next_key: 0,
        }
    }

    pub fn config(&self) -> &SessionizerConfig {
        &self.config
    }

    /// Turns title recording on or off from the next input on. Turning it
    /// off also drops the title of the window in focus, so it is never
    /// written again.
    pub fn set_record_titles(&mut self, on: bool) {
        self.config.record_titles = on;
        if !on && let Some(focus) = &mut self.focus {
            focus.title = None;
        }
    }

    /// The span currently being recorded, if any.
    pub fn current(&self) -> Option<&Focus> {
        self.open.as_ref().map(|o| &o.focus)
    }

    /// Applies one change observed at `now` and returns the storage ops.
    pub fn handle(&mut self, now: Timestamp, input: Input) -> Vec<SpanOp> {
        self.step(now, |s| match input {
            Input::Focus(focus) => s.focus = s.strip_title(focus),
            Input::Idle(idle) => s.idle = idle,
            Input::Locked(locked) => s.locked = locked,
            Input::KeepAwake(on) => s.keep_awake = on,
            Input::Tick => {}
        })
    }

    /// Applies a full snapshot of the session state taken at `now`, as a
    /// polling backend reports it, and returns the storage ops.
    pub fn observe(&mut self, now: Timestamp, state: Observed) -> Vec<SpanOp> {
        self.step(now, |s| {
            s.focus = s.strip_title(state.focus);
            s.idle = state.idle;
            s.locked = state.locked;
            s.keep_awake = state.keep_awake;
        })
    }

    fn step(&mut self, now: Timestamp, update: impl FnOnce(&mut Self)) -> Vec<SpanOp> {
        let mut ops = Vec::new();
        // Clocks can step backwards (NTP); never let a span run backwards.
        let now = self.last_seen.map_or(now, |last| now.max(last));

        if let Some(last) = self.last_seen
            && now.duration_since(last) > self.config.max_gap
        {
            // Suspended or frozen: nothing between `last` and `now` counts.
            self.close(last, &mut ops);
        }
        self.last_seen = Some(now);

        update(self);
        self.reconcile(now, &mut ops);
        ops
    }

    fn strip_title(&self, focus: Option<Focus>) -> Option<Focus> {
        focus.map(|mut f| {
            if !self.config.record_titles {
                f.title = None;
            }
            f
        })
    }

    /// Ends the open span at `now`, for example before the tracker quits or
    /// when tracking is paused.
    pub fn finish(&mut self, now: Timestamp) -> Vec<SpanOp> {
        let now = self.last_seen.map_or(now, |last| now.max(last));
        let mut ops = Vec::new();
        self.close(now, &mut ops);
        ops
    }

    fn counting_focus(&self) -> Option<&Focus> {
        let active = !self.locked && (!self.idle || self.keep_awake);
        self.focus.as_ref().filter(|_| active)
    }

    fn reconcile(&mut self, now: Timestamp, ops: &mut Vec<SpanOp>) {
        let wanted = self.counting_focus().cloned();
        let unchanged = matches!(
            (&self.open, &wanted),
            (Some(open), Some(focus)) if open.focus == *focus
        );

        if unchanged {
            if let Some(open) = &mut self.open
                && now.duration_since(open.last_flush) >= self.config.flush_interval
            {
                open.last_flush = now;
                ops.push(SpanOp::Extend {
                    key: open.key,
                    end: now,
                });
            }
            return;
        }

        self.close(now, ops);
        if let Some(focus) = wanted {
            let key = SpanKey(self.next_key);
            self.next_key += 1;
            ops.push(SpanOp::Open {
                key,
                span: Span {
                    start: now,
                    end: now,
                    app_id: focus.app_id.clone(),
                    kind: EventKind::Foreground,
                    reason: None,
                    title: focus.title.clone(),
                },
            });
            self.open = Some(OpenSpan {
                key,
                focus,
                last_flush: now,
            });
        }
    }

    fn close(&mut self, end: Timestamp, ops: &mut Vec<SpanOp>) {
        if let Some(open) = self.open.take() {
            ops.push(SpanOp::Close { key: open.key, end });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppId;

    /// A fake clock: seconds since an arbitrary epoch.
    fn t(secs: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + secs).unwrap()
    }

    fn focus(app: &str) -> Input {
        Input::Focus(Some(Focus::app(AppId::new(app))))
    }

    fn titled(app: &str, title: &str) -> Input {
        Input::Focus(Some(Focus {
            app_id: AppId::new(app),
            title: Some(title.to_owned()),
        }))
    }

    /// Replays ops the way storage would and returns the finished spans as
    /// `(app, start_secs, end_secs)`.
    fn replay(ops: &[SpanOp]) -> Vec<(String, i64, i64)> {
        let base = t(0);
        let secs = |ts: Timestamp| ts.duration_since(base).as_secs();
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
                    done.push((span.app_id.to_string(), secs(span.start), secs(*end)));
                }
            }
        }
        assert!(open.is_empty(), "spans left open: {open:?}");
        done
    }

    fn run(s: &mut Sessionizer, steps: &[(i64, Input)]) -> Vec<SpanOp> {
        steps
            .iter()
            .flat_map(|(secs, input)| s.handle(t(*secs), input.clone()))
            .collect()
    }

    #[test]
    fn focus_changes_split_spans() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[
                (0, focus("firefox")),
                (10, focus("code")),
                (25, Input::Focus(None)),
            ],
        );
        ops.extend(s.finish(t(30)));
        assert_eq!(
            replay(&ops),
            [("firefox".into(), 0, 10), ("code".into(), 10, 25)]
        );
    }

    #[test]
    fn same_focus_merges_and_flushes_every_30s() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let steps: Vec<_> = std::iter::once((0, focus("code")))
            .chain((1..=20).map(|i| (i * 5, Input::Tick)))
            .collect();
        let ops = run(&mut s, &steps);
        let extends: Vec<_> = ops
            .iter()
            .filter_map(|op| match op {
                SpanOp::Extend { end, .. } => Some(end.duration_since(t(0)).as_secs()),
                _ => None,
            })
            .collect();
        assert_eq!(extends, [30, 60, 90]);
        assert_eq!(
            ops.iter()
                .filter(|op| matches!(op, SpanOp::Open { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn idle_and_lock_stop_counting() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[
                (0, focus("code")),
                (20, Input::Idle(true)),
                (40, Input::Idle(false)),
                (50, Input::Locked(true)),
                (55, Input::Idle(false)),
                (58, Input::Locked(false)),
            ],
        );
        ops.extend(s.finish(t(60)));
        assert_eq!(
            replay(&ops),
            [
                ("code".into(), 0, 20),
                ("code".into(), 40, 50),
                ("code".into(), 58, 60)
            ]
        );
    }

    #[test]
    fn keep_awake_counts_while_idle_but_not_while_locked() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[
                (0, focus("mpv")),
                (5, Input::KeepAwake(true)),
                (10, Input::Idle(true)),
                (40, Input::Locked(true)),
                (50, Input::Locked(false)),
                (55, Input::KeepAwake(false)),
            ],
        );
        ops.extend(s.finish(t(60)));
        assert_eq!(
            replay(&ops),
            [("mpv".into(), 0, 40), ("mpv".into(), 50, 55)]
        );
    }

    #[test]
    fn suspend_gap_ends_span_at_last_input() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[(0, focus("code")), (5, Input::Tick), (3600, Input::Tick)],
        );
        ops.extend(s.finish(t(3610)));
        assert_eq!(
            replay(&ops),
            [("code".into(), 0, 5), ("code".into(), 3600, 3610)]
        );
    }

    #[test]
    fn clock_stepping_back_never_shrinks_a_span() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[
                (0, focus("code")),
                (20, Input::Tick),
                (10, focus("firefox")),
            ],
        );
        ops.extend(s.finish(t(25)));
        assert_eq!(
            replay(&ops),
            [("code".into(), 0, 20), ("firefox".into(), 20, 25)]
        );
    }

    #[test]
    fn titles_dropped_unless_enabled() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[(0, titled("code", "a.rs")), (10, titled("code", "b.rs"))],
        );
        ops.extend(s.finish(t(20)));
        assert_eq!(replay(&ops), [("code".into(), 0, 20)]);
        assert!(
            ops.iter()
                .all(|op| !matches!(op, SpanOp::Open { span, .. } if span.title.is_some()))
        );

        let mut s = Sessionizer::new(SessionizerConfig {
            record_titles: true,
            ..SessionizerConfig::default()
        });
        let mut ops = run(
            &mut s,
            &[(0, titled("code", "a.rs")), (10, titled("code", "b.rs"))],
        );
        ops.extend(s.finish(t(20)));
        assert_eq!(
            replay(&ops),
            [("code".into(), 0, 10), ("code".into(), 10, 20)]
        );
    }

    #[test]
    fn focus_change_while_idle_does_not_count() {
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = run(
            &mut s,
            &[
                (0, focus("code")),
                (10, Input::Idle(true)),
                (30, focus("firefox")),
                (45, Input::Idle(false)),
            ],
        );
        ops.extend(s.finish(t(50)));
        assert_eq!(
            replay(&ops),
            [("code".into(), 0, 10), ("firefox".into(), 45, 50)]
        );
    }

    #[test]
    fn snapshots_match_individual_inputs() {
        let state = |app: Option<&str>, idle, locked| Observed {
            focus: app.map(|a| Focus::app(AppId::new(a))),
            idle,
            locked,
            keep_awake: false,
        };
        let mut s = Sessionizer::new(SessionizerConfig::default());
        let mut ops = Vec::new();
        for (secs, obs) in [
            (0, state(Some("code"), false, false)),
            (1, state(Some("code"), false, false)),
            (5, state(Some("firefox"), false, false)),
            (9, state(Some("firefox"), true, false)),
            (12, state(Some("firefox"), false, true)),
            (15, state(None, false, false)),
            (18, state(Some("code"), false, false)),
        ] {
            ops.extend(s.observe(t(secs), obs));
        }
        ops.extend(s.finish(t(20)));
        assert_eq!(
            replay(&ops),
            [
                ("code".into(), 0, 5),
                ("firefox".into(), 5, 9),
                ("code".into(), 18, 20)
            ]
        );
    }
}
