# SigmaOS-pomodoro

Pomodoro focus timer — work/break cycles, stats, JSON output

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-pomodoro`, `pomodoro_timer`
- **Depends on:** none declared
- **Test evidence:** `16 tests (8 unit + 8 CLI); live start/skip/stats cycle verified; clippy -D warnings clean`
- **Next milestone:** Desktop notifications, state locking, per-task stats

## Overview

Pomodoro focus timer for SigmaOS — work/break cycles with persistent
state, inspired by GNOME Pomodoro. Clean-room Rust implementation,
zero external dependencies.

## Features

- Classic cycle: **work → short break**, **long break every N sessions**
- Configurable durations (`--work/--short/--long` minutes, `--every N`)
- Persistent state file (`$SIGMAOS_POMO_STATE` or XDG state dir) —
  survives across invocations; phase transitions are caught up lazily
  on the next command (with a stderr notice)
- Catch-up semantics: `advance()` walks through *all* expired phases,
  so suspended timers resolve correctly and stats stay accurate
- Commands: `start`, `status` (text/`--json`), `tick`, `skip`, `stop`,
  `stats` (text/`--json`), `run` (live countdown with bell on
  transition)
- Lifetime stats: sessions, focus time, break time, cycle position

## Usage

```sh
sigmaos-pomodoro start --work 25 --short 5 --long 15 --every 4
sigmaos-pomodoro status           # work — 24:59 remaining (98%)
sigmaos-pomodoro skip             # end current phase early
sigmaos-pomodoro stats            # sessions: 3 | focus: 01:15:00 | …
sigmaos-pomodoro run              # live countdown until phase ends
sigmaos-pomodoro stop             # reset
```

## Known limitations

- No desktop notifications (bell char on `run` transition only) —
  notification-daemon integration is a future milestone
- State is a single local file — no locking (don't run two CLIs on
  the same state file concurrently)
- `skip` credits only elapsed time toward stats (not full duration)

## Development

```sh
cargo build && cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

MSRV: Rust 1.75. `#![forbid(unsafe_code)]`.

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-pomodoro)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
