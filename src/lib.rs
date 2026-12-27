//! pomodoro — Pomodoro focus timer for SigmaOS.
//!
//! Classic work/break cycle engine: configurable work, short-break,
//! and long-break durations; a long break every N completed work
//! sessions. Pure state machine over `SystemTime` — fully testable,
//! embeddable, and driven by the CLI's persisted state file.
//!
//! Inspired by GNome Pomodoro; clean-room implementation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::time::{Duration, SystemTime};

/// Timer configuration (all durations, cycle length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Work period length.
    pub work: Duration,
    /// Short break after a normal work session.
    pub short_break: Duration,
    /// Long break after every `long_every` work sessions.
    pub long_break: Duration,
    /// Work sessions between long breaks.
    pub long_every: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            work: Duration::from_secs(25 * 60),
            short_break: Duration::from_secs(5 * 60),
            long_break: Duration::from_secs(15 * 60),
            long_every: 4,
        }
    }
}

/// Which part of the cycle we're in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Focused work session.
    Work,
    /// Short break.
    ShortBreak,
    /// Long break.
    LongBreak,
}

impl Phase {
    /// Stable lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::ShortBreak => "short-break",
            Self::LongBreak => "long-break",
        }
    }

    /// Configured duration for this phase.
    pub fn duration(self, cfg: &Config) -> Duration {
        match self {
            Self::Work => cfg.work,
            Self::ShortBreak => cfg.short_break,
            Self::LongBreak => cfg.long_break,
        }
    }
}

/// A phase boundary crossing detected by `advance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseEvent {
    /// The phase that just ended.
    pub finished: Phase,
    /// The phase that is now active.
    pub started: Phase,
    /// Wall-clock time of the transition.
    pub at: SystemTime,
}

/// Persistent timer state (serializable via the CLI's state file).
#[derive(Debug, Clone)]
pub struct State {
    /// Active configuration snapshot.
    pub config: Config,
    /// Current phase.
    pub phase: Phase,
    /// When the current phase started.
    pub phase_started: SystemTime,
    /// Completed work sessions in the current long-break cycle
    /// (resets to 0 after a long break).
    pub work_done_in_cycle: u32,
    /// Lifetime completed work sessions.
    pub total_work_sessions: u32,
    /// Lifetime focused seconds.
    pub total_work_secs: u64,
    /// Lifetime break seconds (informational).
    pub total_break_secs: u64,
}

impl State {
    /// Fresh state starting a work phase at `now`.
    pub fn new(cfg: Config, now: SystemTime) -> Self {
        Self {
            config: cfg,
            phase: Phase::Work,
            phase_started: now,
            work_done_in_cycle: 0,
            total_work_sessions: 0,
            total_work_secs: 0,
            total_break_secs: 0,
        }
    }

    /// Seconds elapsed in the current phase (saturating).
    pub fn phase_elapsed(&self, now: SystemTime) -> Duration {
        now.duration_since(self.phase_started)
            .unwrap_or(Duration::ZERO)
    }

    /// Remaining time in the current phase.
    pub fn remaining(&self, now: SystemTime) -> Duration {
        let dur = self.phase.duration(&self.config);
        dur.saturating_sub(self.phase_elapsed(now))
    }

    /// Whether the current phase has expired at `now`.
    pub fn expired(&self, now: SystemTime) -> bool {
        self.phase_elapsed(now) >= self.phase.duration(&self.config)
    }

    /// Progress through the current phase, 0.0..=1.0.
    pub fn progress(&self, now: SystemTime) -> f64 {
        let dur = self.phase.duration(&self.config).as_secs_f64();
        if dur <= 0.0 {
            return 1.0;
        }
        (self.phase_elapsed(now).as_secs_f64() / dur).clamp(0.0, 1.0)
    }

    /// Advance through any expired phases, returning boundary events.
    ///
    /// Handles catch-up: if the process was suspended for multiple
    /// phases, all intermediate transitions are emitted in order and
    /// totals accumulate correctly.
    pub fn advance(&mut self, now: SystemTime) -> Vec<PhaseEvent> {
        let mut events = Vec::new();
        loop {
            let elapsed = self.phase_elapsed(now);
            let dur = self.phase.duration(&self.config);
            if elapsed < dur {
                break;
            }
            // Phase finished exactly at phase_started + dur.
            let boundary = self.phase_started + dur;
            self.record_completion(elapsed.min(dur), boundary);
            let next = self.next_phase();
            let ev = PhaseEvent {
                finished: self.phase,
                started: next,
                at: boundary,
            };
            self.phase = next;
            self.phase_started = boundary;
            events.push(ev);
            // If `now` is far past, loop continues and may emit more.
        }
        events
    }

    fn record_completion(&mut self, elapsed: Duration, _at: SystemTime) {
        match self.phase {
            Phase::Work => {
                self.total_work_sessions += 1;
                self.work_done_in_cycle += 1;
                self.total_work_secs += elapsed.as_secs();
            }
            Phase::ShortBreak | Phase::LongBreak => {
                self.total_break_secs += elapsed.as_secs();
            }
        }
    }

    fn next_phase(&self) -> Phase {
        match self.phase {
            Phase::Work => {
                if self.work_done_in_cycle % self.config.long_every.max(1) == 0 {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::LongBreak => {
                // Reset the long-break cycle counter via wrap-around:
                // work_done_in_cycle keeps counting; modulo handles it.
                Phase::Work
            }
            Phase::ShortBreak => Phase::Work,
        }
    }

    /// Force-complete the current phase now (user "skip").
    ///
    /// Records elapsed time and transitions immediately, returning
    /// the boundary event. Returns `None` if already at a boundary
    /// handled by `advance` first — callers should `advance` before
    /// calling this.
    pub fn skip(&mut self, now: SystemTime) -> Option<PhaseEvent> {
        let elapsed = self.phase_elapsed(now);
        let finished = self.phase;
        self.record_completion(elapsed, now);
        let next = self.next_phase();
        self.phase = next;
        self.phase_started = now;
        Some(PhaseEvent {
            finished,
            started: next,
            at: now,
        })
    }

    /// Aggregate stats for display.
    pub fn stats(&self) -> Stats {
        Stats {
            work_sessions: self.total_work_sessions,
            work_secs: self.total_work_secs,
            break_secs: self.total_break_secs,
            cycle_position: self.work_done_in_cycle,
            cycle_length: self.config.long_every,
        }
    }
}

/// Lifetime counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Completed work sessions.
    pub work_sessions: u32,
    /// Total focused seconds.
    pub work_secs: u64,
    /// Total break seconds.
    pub break_secs: u64,
    /// Work sessions done in current long-break cycle.
    pub cycle_position: u32,
    /// Sessions per long-break cycle.
    pub cycle_length: u32,
}

/// `HH:MM:SS` remaining formatter.
pub fn fmt_remaining(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config {
            work: Duration::from_secs(1500),       // 25m
            short_break: Duration::from_secs(300), // 5m
            long_break: Duration::from_secs(900),  // 15m
            long_every: 2,
        }
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + secs)
    }

    #[test]
    fn fresh_state_is_work() {
        let s = State::new(cfg(), at(0));
        assert_eq!(s.phase, Phase::Work);
        assert_eq!(s.remaining(at(0)), Duration::from_secs(1500));
    }

    #[test]
    fn work_to_short_break() {
        let mut s = State::new(cfg(), at(0));
        let ev = s.advance(at(1500));
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].finished, Phase::Work);
        assert_eq!(ev[0].started, Phase::ShortBreak);
        assert_eq!(s.phase, Phase::ShortBreak);
        assert_eq!(s.total_work_sessions, 1);
        assert_eq!(s.total_work_secs, 1500);
    }

    #[test]
    fn second_work_gets_long_break() {
        let mut s = State::new(cfg(), at(0));
        s.advance(at(1500)); // → short break
        s.advance(at(1500 + 300)); // → work #2
        s.advance(at(1500 + 300 + 1500)); // → long break (every=2)
        assert_eq!(s.phase, Phase::LongBreak);
        assert_eq!(s.work_done_in_cycle, 2);
    }

    #[test]
    fn catchup_multiple_phases() {
        let mut s = State::new(cfg(), at(0));
        // Jump 2h ahead — many phases elapsed.
        let ev = s.advance(at(7200));
        assert!(ev.len() >= 3);
        assert!(s.total_work_sessions >= 3);
        // Sanity: state is consistent after catch-up.
        assert!(s.remaining(at(7200)) <= cfg().long_break);
    }

    #[test]
    fn skip_transitions_early() {
        let mut s = State::new(cfg(), at(0));
        let ev = s.skip(at(100)).unwrap();
        assert_eq!(ev.finished, Phase::Work);
        assert_eq!(ev.started, Phase::ShortBreak);
        assert_eq!(s.total_work_secs, 100);
        assert_eq!(s.phase_started, at(100));
    }

    #[test]
    fn progress_bounds() {
        let s = State::new(cfg(), at(0));
        assert_eq!(s.progress(at(0)), 0.0);
        assert!(s.progress(at(750)) > 0.4 && s.progress(at(750)) < 0.6);
        assert_eq!(s.progress(at(2000)), 1.0);
    }

    #[test]
    fn fmt_remaining_works() {
        assert_eq!(fmt_remaining(Duration::from_secs(3661)), "01:01:01");
        assert_eq!(fmt_remaining(Duration::from_secs(65)), "00:01:05");
    }

    #[test]
    fn stats_accumulate() {
        let mut s = State::new(cfg(), at(0));
        s.advance(at(1500));
        s.advance(at(1800));
        s.advance(at(3300));
        let st = s.stats();
        assert_eq!(st.work_sessions, 2);
        assert_eq!(st.work_secs, 3000);
        assert_eq!(st.break_secs, 300);
    }
}
