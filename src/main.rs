#![forbid(unsafe_code)]

//! sigmaos-pomodoro — Pomodoro focus timer CLI.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use sigmaos_pomodoro_lib as pomo;

fn usage() -> &'static str {
    "sigmaos-pomodoro — Pomodoro focus timer\n\
     \n\
     USAGE:\n  \
       sigmaos-pomodoro start [--work MIN] [--short MIN] [--long MIN] [--every N]\n  \
       sigmaos-pomodoro status [--json]\n  \
       sigmaos-pomodoro tick [--json]        (advance state, print transitions)\n  \
       sigmaos-pomodoro skip                 (end current phase early)\n  \
       sigmaos-pomodoro stop                 (reset timer)\n  \
       sigmaos-pomodoro stats [--json]\n  \
       sigmaos-pomodoro run                  (countdown loop until phase ends)\n\
     Defaults: 25m work / 5m short break / 15m long break every 4 sessions.\n  \
     State persists in $SIGMAOS_POMO_STATE or XDG state dir.\n"
}

fn state_path() -> PathBuf {
    if let Ok(p) = std::env::var("SIGMAOS_POMO_STATE") {
        return PathBuf::from(p);
    }
    let base = std::env::var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/state")
        });
    base.join("sigmaos-pomodoro/state.txt")
}

fn now() -> SystemTime {
    SystemTime::now()
}

fn epoch(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn from_epoch(s: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(s)
}

fn save_state(s: &pomo::State) -> Result<(), String> {
    let p = state_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let c = s.config;
    let text = format!(
        "config_work={}\nconfig_short={}\nconfig_long={}\nconfig_every={}\nphase={}\nphase_started={}\nwork_done_in_cycle={}\ntotal_work_sessions={}\ntotal_work_secs={}\ntotal_break_secs={}\n",
        c.work.as_secs(),
        c.short_break.as_secs(),
        c.long_break.as_secs(),
        c.long_every,
        s.phase.name(),
        epoch(s.phase_started),
        s.work_done_in_cycle,
        s.total_work_sessions,
        s.total_work_secs,
        s.total_break_secs,
    );
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

fn load_state() -> Result<Option<pomo::State>, String> {
    let p = state_path();
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    let mut kv = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.to_string(), v.to_string());
        }
    }
    let get = |k: &str| -> Result<u64, String> {
        kv.get(k)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("corrupt state file: missing/invalid {k}"))
    };
    let phase = match kv.get("phase").map(String::as_str) {
        Some("work") => pomo::Phase::Work,
        Some("short-break") => pomo::Phase::ShortBreak,
        Some("long-break") => pomo::Phase::LongBreak,
        _ => return Err("corrupt state file: bad phase".into()),
    };
    Ok(Some(pomo::State {
        config: pomo::Config {
            work: Duration::from_secs(get("config_work")?),
            short_break: Duration::from_secs(get("config_short")?),
            long_break: Duration::from_secs(get("config_long")?),
            long_every: get("config_every")? as u32,
        },
        phase,
        phase_started: from_epoch(get("phase_started")?),
        work_done_in_cycle: get("work_done_in_cycle")? as u32,
        total_work_sessions: get("total_work_sessions")? as u32,
        total_work_secs: get("total_work_secs")?,
        total_break_secs: get("total_break_secs")?,
    }))
}

fn require_state() -> Result<pomo::State, String> {
    // Advance through expired phases before handing state back.
    let mut s = load_state()?.ok_or("no timer running — use `start`")?;
    let t = now();
    let events = s.advance(t);
    if !events.is_empty() {
        save_state(&s)?;
        for e in &events {
            eprintln!(
                "phase ended: {} → now {}",
                e.finished.name(),
                e.started.name()
            );
        }
    }
    Ok(s)
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return Err(format!("missing command\n{}", usage()));
    };
    if cmd == "-h" || cmd == "--help" {
        print!("{}", usage());
        return Ok(ExitCode::SUCCESS);
    }
    let json = args[1..].iter().any(|a| a == "--json");

    match cmd.as_str() {
        "start" => {
            let mut cfg = pomo::Config::default();
            let mut i = 1;
            let av = &args;
            while i < av.len() {
                match av[i].as_str() {
                    "--work" => {
                        i += 1;
                        cfg.work = Duration::from_secs(
                            av.get(i)
                                .and_then(|v| v.parse::<u64>().ok())
                                .ok_or("--work needs minutes")?
                                * 60,
                        );
                    }
                    "--short" => {
                        i += 1;
                        cfg.short_break = Duration::from_secs(
                            av.get(i)
                                .and_then(|v| v.parse::<u64>().ok())
                                .ok_or("--short needs minutes")?
                                * 60,
                        );
                    }
                    "--long" => {
                        i += 1;
                        cfg.long_break = Duration::from_secs(
                            av.get(i)
                                .and_then(|v| v.parse::<u64>().ok())
                                .ok_or("--long needs minutes")?
                                * 60,
                        );
                    }
                    "--every" => {
                        i += 1;
                        cfg.long_every = av
                            .get(i)
                            .and_then(|v| v.parse().ok())
                            .ok_or("--every needs a count")?;
                    }
                    "--json" => {}
                    other => return Err(format!("unknown option: {other}")),
                }
                i += 1;
            }
            if cfg.work.is_zero() || cfg.long_every == 0 {
                return Err("work must be > 0 and --every > 0".into());
            }
            let s = pomo::State::new(cfg, now());
            save_state(&s)?;
            println!(
                "started: {} work ({}), {} short break, {} long break every {}",
                pomo::fmt_remaining(cfg.work),
                cfg.work.as_secs() / 60,
                pomo::fmt_remaining(cfg.short_break),
                pomo::fmt_remaining(cfg.long_break),
                cfg.long_every
            );
        }
        "status" => {
            let s = require_state()?;
            let t = now();
            if json {
                println!(
                    "{{\"phase\":\"{}\",\"remaining_secs\":{},\"progress\":{:.3}}}",
                    s.phase.name(),
                    s.remaining(t).as_secs(),
                    s.progress(t)
                );
            } else {
                println!(
                    "{} — {} remaining ({:.0}%)",
                    s.phase.name(),
                    pomo::fmt_remaining(s.remaining(t)),
                    s.progress(t) * 100.0
                );
            }
        }
        "tick" => {
            let s = require_state()?;
            let t = now();
            if json {
                println!(
                    "{{\"phase\":\"{}\",\"remaining_secs\":{}}}",
                    s.phase.name(),
                    s.remaining(t).as_secs()
                );
            } else {
                println!(
                    "{} — {}",
                    s.phase.name(),
                    pomo::fmt_remaining(s.remaining(t))
                );
            }
        }
        "skip" => {
            let mut s = require_state()?;
            let t = now();
            match s.skip(t) {
                Some(e) => {
                    save_state(&s)?;
                    println!("skipped {} → {}", e.finished.name(), e.started.name());
                }
                None => println!("nothing to skip"),
            }
        }
        "stop" => {
            let p = state_path();
            match std::fs::remove_file(&p) {
                Ok(()) => println!("timer stopped"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    println!("no timer running")
                }
                Err(e) => return Err(format!("{e}")),
            }
        }
        "stats" => {
            let s = require_state()?;
            let st = s.stats();
            if json {
                println!(
                    "{{\"work_sessions\":{},\"work_secs\":{},\"break_secs\":{},\"cycle\":\"{}/{}\"}}",
                    st.work_sessions, st.work_secs, st.break_secs,
                    st.cycle_position, st.cycle_length
                );
            } else {
                println!(
                    "sessions: {} | focus: {} | breaks: {} | cycle {}/{}",
                    st.work_sessions,
                    fmt_hms(st.work_secs),
                    fmt_hms(st.break_secs),
                    st.cycle_position,
                    st.cycle_length
                );
            }
        }
        "run" => {
            use std::io::Write;
            let mut s = require_state()?;
            let start_phase = s.phase;
            loop {
                let t = now();
                let events = s.advance(t);
                for e in &events {
                    println!(
                        "\x07{} finished — starting {}",
                        e.finished.name(),
                        e.started.name()
                    );
                }
                if !events.is_empty() {
                    save_state(&s)?;
                }
                if s.phase != start_phase {
                    break;
                }
                let rem = s.remaining(t);
                print!(
                    "\r{} {} remaining   ",
                    s.phase.name(),
                    pomo::fmt_remaining(rem)
                );
                std::io::stdout().flush().ok();
                std::thread::sleep(Duration::from_secs(1));
            }
            println!();
        }
        other => return Err(format!("unknown command: {other}\n{}", usage())),
    }
    Ok(ExitCode::SUCCESS)
}

fn fmt_hms(secs: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("sigmaos-pomodoro: {e}");
            ExitCode::from(2)
        }
    }
}
