//! Break reminders: a timer of continuous use that asks for a break after
//! the interval, with snooze and skip.
//!
//! Only time at the computer counts as use. A stretch of at least
//! [`BREAK_LENGTH`] away (screen locked, no input, or the machine asleep)
//! counts as a break and starts the count again. Shorter absences neither
//! count as use nor reset it.
//!
//! The caller feeds [`BreakTimer::observe`] about once a second with the
//! user's [`Presence`] and shows a reminder for every [`BreakEvent::Due`].

use jiff::{SignedDuration, Timestamp};

/// How long away from the computer counts as a break.
pub const BREAK_LENGTH: SignedDuration = SignedDuration::from_mins(5);

/// A longer silence between two observations means the machine was asleep
/// or the caller was frozen; the gap counts as time away.
const MAX_GAP: SignedDuration = SignedDuration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakConfig {
    pub enabled: bool,
    /// Continuous use before a reminder.
    pub interval: SignedDuration,
    /// How long Snooze waits, and how soon an ignored reminder repeats.
    pub snooze: SignedDuration,
}

impl Default for BreakConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval: SignedDuration::from_mins(60),
            snooze: SignedDuration::from_mins(10),
        }
    }
}

/// Where the user is, as far as breaks are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// Using the computer, or watching something on it.
    Present,
    /// Away since the given time: locked, or no input since then.
    Away { since: Timestamp },
    /// Tracking is paused: the timer neither counts nor resets.
    Paused,
}

/// Something worth telling the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakEvent {
    /// Time for a break, after `used` of continuous use.
    Due { used: SignedDuration },
    /// A break was taken; the count starts again.
    Taken,
}

/// What the timer shows, for the tray and the app window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakState {
    Off,
    Paused,
    /// Counting toward the next reminder.
    Counting {
        used: SignedDuration,
        next_in: SignedDuration,
    },
    /// A reminder is showing and has not been snoozed or skipped.
    Due {
        used: SignedDuration,
    },
}

#[derive(Clone, Debug)]
pub struct BreakTimer {
    config: BreakConfig,
    /// Continuous use since the last break.
    used: SignedDuration,
    /// The value of `used` at which the next reminder fires.
    next_at: SignedDuration,
    /// A reminder fired and was neither snoozed nor skipped.
    due: bool,
    away_since: Option<Timestamp>,
    paused: bool,
    last_seen: Option<Timestamp>,
}

impl BreakTimer {
    pub fn new(config: BreakConfig) -> Self {
        Self {
            config,
            used: SignedDuration::ZERO,
            next_at: config.interval,
            due: false,
            away_since: None,
            paused: false,
            last_seen: None,
        }
    }

    pub fn config(&self) -> &BreakConfig {
        &self.config
    }

    /// Applies new settings. Use so far is kept; the next reminder comes
    /// after the new interval, or right away if that has already passed.
    /// Turning reminders back on starts the count from zero.
    pub fn set_config(&mut self, config: BreakConfig) {
        if config == self.config {
            return;
        }
        let was_enabled = self.config.enabled;
        self.config = config;
        if config.enabled && !was_enabled {
            self.restart();
        } else {
            self.next_at = config.interval;
            self.due = false;
        }
    }

    /// Records the user's presence at `now`.
    pub fn observe(&mut self, now: Timestamp, presence: Presence) -> Option<BreakEvent> {
        // Clocks can step backwards (NTP); never count negative time.
        let now = self.last_seen.map_or(now, |last| now.max(last));
        let gap = self
            .last_seen
            .map_or(SignedDuration::ZERO, |last| now.duration_since(last));
        let was_present = self.away_since.is_none() && !self.paused;
        self.last_seen = Some(now);

        if presence == Presence::Paused {
            self.paused = true;
            return None;
        }
        self.paused = false;

        let mut event = None;
        if gap > MAX_GAP {
            // Asleep: the gap is time away, from the last observation.
            let since = now - gap;
            self.away_since = Some(self.away_since.map_or(since, |s| s.min(since)));
        } else if was_present && presence == Presence::Present {
            self.used += gap;
        }

        if let Presence::Away { since } = presence {
            let since = since.min(now);
            self.away_since = Some(self.away_since.map_or(since, |s| s.min(since)));
        }
        if let Some(since) = self.away_since
            && now.duration_since(since) >= BREAK_LENGTH
        {
            if self.used > SignedDuration::ZERO || self.due {
                event = Some(BreakEvent::Taken);
            }
            self.restart();
            // Still away: keep the start so a longer absence is one break.
            if presence != Presence::Present {
                self.away_since = Some(since);
            }
        }
        if presence == Presence::Present {
            self.away_since = None;
        }

        if self.config.enabled && presence == Presence::Present && self.used >= self.next_at {
            self.due = true;
            // An ignored reminder repeats after the snooze time.
            self.next_at = self.used + self.config.snooze;
            event = Some(BreakEvent::Due { used: self.used });
        }
        if !self.config.enabled {
            return None;
        }
        event
    }

    /// Reminds again after the snooze time.
    pub fn snooze(&mut self) {
        self.next_at = self.used + self.config.snooze;
        self.due = false;
    }

    /// Skips this break: the count starts again without one.
    pub fn skip(&mut self) {
        self.restart();
    }

    pub fn state(&self) -> BreakState {
        if !self.config.enabled {
            BreakState::Off
        } else if self.paused {
            BreakState::Paused
        } else if self.due {
            BreakState::Due { used: self.used }
        } else {
            BreakState::Counting {
                used: self.used,
                next_in: (self.next_at - self.used).max(SignedDuration::ZERO),
            }
        }
    }

    fn restart(&mut self) {
        self.used = SignedDuration::ZERO;
        self.next_at = self.config.interval;
        self.due = false;
        self.away_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Timestamp {
        "2026-11-26T10:00:00Z".parse().unwrap()
    }

    fn secs(n: i64) -> SignedDuration {
        SignedDuration::from_secs(n)
    }

    fn mins(n: i64) -> SignedDuration {
        SignedDuration::from_mins(n)
    }

    /// A timer with a fake clock that ticks once a second.
    struct Clock {
        timer: BreakTimer,
        now: Timestamp,
        events: Vec<(SignedDuration, BreakEvent)>,
    }

    impl Clock {
        fn new(config: BreakConfig) -> Self {
            let mut timer = BreakTimer::new(config);
            assert_eq!(timer.observe(t0(), Presence::Present), None);
            Self {
                timer,
                now: t0(),
                events: Vec::new(),
            }
        }

        /// Ticks once a second for `length` with `presence` computed per tick.
        fn run(&mut self, length: SignedDuration, presence: impl Fn(Timestamp) -> Presence) {
            let end = self.now + length;
            while self.now < end {
                self.now += secs(1);
                if let Some(event) = self.timer.observe(self.now, presence(self.now)) {
                    self.events.push((self.now.duration_since(t0()), event));
                }
            }
        }

        fn present(&mut self, length: SignedDuration) {
            self.run(length, |_| Presence::Present);
        }

        /// Away from now on, as an idle monitor reports it: no input since
        /// the start of the absence.
        fn away(&mut self, length: SignedDuration) {
            let since = self.now;
            self.run(length, move |_| Presence::Away { since });
        }
    }

    fn config(interval: i64, snooze: i64) -> BreakConfig {
        BreakConfig {
            enabled: true,
            interval: mins(interval),
            snooze: mins(snooze),
        }
    }

    #[test]
    fn reminds_after_the_interval_of_use() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(59));
        assert!(clock.events.is_empty());
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: mins(59),
                next_in: mins(1)
            }
        );
        clock.present(mins(1));
        assert_eq!(
            clock.events,
            [(mins(60), BreakEvent::Due { used: mins(60) })]
        );
        assert_eq!(clock.timer.state(), BreakState::Due { used: mins(60) });
    }

    #[test]
    fn an_ignored_reminder_repeats_after_the_snooze_time() {
        let mut clock = Clock::new(config(2, 1));
        clock.present(mins(4));
        assert_eq!(
            clock.events,
            [
                (mins(2), BreakEvent::Due { used: mins(2) }),
                (mins(3), BreakEvent::Due { used: mins(3) }),
                (mins(4), BreakEvent::Due { used: mins(4) }),
            ]
        );
    }

    #[test]
    fn snooze_delays_the_next_reminder() {
        let mut clock = Clock::new(config(2, 10));
        clock.present(mins(2));
        assert_eq!(clock.events.len(), 1);
        clock.timer.snooze();
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: mins(2),
                next_in: mins(10)
            }
        );
        clock.present(mins(9) + secs(59));
        assert_eq!(clock.events.len(), 1);
        clock.present(secs(1));
        assert_eq!(
            clock.events[1],
            (mins(12), BreakEvent::Due { used: mins(12) })
        );
    }

    #[test]
    fn skip_starts_a_full_interval_without_a_break() {
        let mut clock = Clock::new(config(2, 1));
        clock.present(mins(2));
        clock.timer.skip();
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: SignedDuration::ZERO,
                next_in: mins(2)
            }
        );
        clock.present(mins(2));
        assert_eq!(
            clock.events[1],
            (mins(4), BreakEvent::Due { used: mins(2) })
        );
    }

    #[test]
    fn five_minutes_away_is_a_break() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(50));
        clock.away(mins(5));
        assert_eq!(clock.events, [(mins(55), BreakEvent::Taken)]);
        // The count starts again while still away, so the tray shows a
        // full interval.
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: SignedDuration::ZERO,
                next_in: mins(60)
            }
        );
        // A longer absence is still one break.
        clock.away(mins(10));
        assert_eq!(clock.events.len(), 1);
        // The second of coming back is not use yet.
        clock.present(mins(60));
        assert_eq!(clock.events.len(), 1);
        clock.present(secs(1));
        assert!(matches!(clock.events[1].1, BreakEvent::Due { used } if used == mins(60)));
    }

    #[test]
    fn idle_reported_late_still_counts_from_the_last_input() {
        // The tracker reports idle only after the idle threshold, with the
        // absence starting at the last input.
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(30));
        let last_input = clock.now;
        // No input, but not idle yet: reading still counts as use.
        clock.present(BREAK_LENGTH - secs(1));
        clock.run(secs(1), move |_| Presence::Away { since: last_input });
        assert_eq!(clock.events, [(mins(35), BreakEvent::Taken)]);
    }

    #[test]
    fn a_short_absence_neither_counts_nor_resets() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(30));
        clock.away(mins(4));
        clock.present(mins(10));
        assert!(clock.events.is_empty());
        // Neither the absence nor the second of coming back counts.
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: mins(40) - secs(1),
                next_in: mins(20) + secs(1)
            }
        );
    }

    #[test]
    fn a_break_clears_a_due_reminder() {
        let mut clock = Clock::new(config(2, 10));
        clock.present(mins(2));
        assert!(matches!(clock.timer.state(), BreakState::Due { .. }));
        clock.away(mins(5));
        assert_eq!(clock.events[1], (mins(7), BreakEvent::Taken));
        assert!(matches!(clock.timer.state(), BreakState::Counting { .. }));
    }

    #[test]
    fn sleep_counts_as_time_away() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(40));
        clock.now += mins(30);
        assert_eq!(
            clock.timer.observe(clock.now, Presence::Present),
            Some(BreakEvent::Taken)
        );
        // A short sleep is only a short absence.
        clock.present(mins(10));
        clock.now += mins(2);
        assert_eq!(clock.timer.observe(clock.now, Presence::Present), None);
        assert!(
            matches!(clock.timer.state(), BreakState::Counting { used, .. } if used == mins(10))
        );
    }

    #[test]
    fn pause_freezes_the_count() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(20));
        clock.run(mins(30), |_| Presence::Paused);
        assert_eq!(clock.timer.state(), BreakState::Paused);
        clock.present(mins(1));
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: mins(21) - secs(1),
                next_in: mins(39) + secs(1)
            }
        );
        assert!(clock.events.is_empty());
    }

    #[test]
    fn disabled_reminders_stay_quiet_and_restart_when_enabled() {
        let mut clock = Clock::new(BreakConfig {
            enabled: false,
            ..config(2, 1)
        });
        clock.present(mins(10));
        assert!(clock.events.is_empty());
        assert_eq!(clock.timer.state(), BreakState::Off);

        clock.timer.set_config(config(2, 1));
        assert_eq!(
            clock.timer.state(),
            BreakState::Counting {
                used: SignedDuration::ZERO,
                next_in: mins(2)
            }
        );
        clock.present(mins(2));
        assert_eq!(clock.events.len(), 1);
    }

    #[test]
    fn a_shorter_interval_applies_to_the_use_so_far() {
        let mut clock = Clock::new(config(60, 10));
        clock.present(mins(30));
        clock.timer.set_config(config(20, 10));
        clock.present(secs(1));
        assert_eq!(clock.events.len(), 1);
        assert!(matches!(clock.events[0].1, BreakEvent::Due { .. }));
    }
}
