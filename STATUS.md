# STATUS — SigmaOS-pomodoro

**Maturity:** Beta
**Language:** Rust (zero external dependencies)

## Implemented

- `Config`/`Phase`/`State`/`PhaseEvent`/`Stats` model; pure
  `SystemTime`-based state machine — `advance()` handles multi-phase
  catch-up, `skip()` force-transitions, `progress()`/`remaining()`
- Long-break scheduling via `work_done_in_cycle % long_every`
- CLI: `start`/`status`/`tick`/`skip`/`stop`/`stats`/`run`; `--json`
  on status+stats; key=value state file with `SIGMAOS_POMO_STATE`
  override; lazy phase catch-up with stderr notice on any command
- 16 tests (8 unit incl. catch-up/skip/stats + 8 CLI incl. forged
  expired-state transition), clippy `-D warnings` clean, fmt clean
- Live-verified: start→status(json)→skip→status→stats→stop cycle

## Known limitations

- No OS notifications / tray applet (bell char only in `run`)
- Single-writer state file, no locking
- `skip` undercounts break/work time vs. real elapsed (by design:
  only elapsed counts)
- `run` exits when the *starting* phase ends (one phase per invocation)

## Test evidence

`cargo test` — 16 passed.

## Next milestones

- `notify-send`/D-Bus notification on phase end (optional dep)
- State-file locking or XDG runtime dir migration
- `--task` labels per session for stats breakdown
