//! Integration tests for sigmaos-pomodoro CLI.

use std::path::PathBuf;
use std::process::Command;

fn state_file(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pomo-state-{}-{}", std::process::id(), tag))
}

fn run(args: &[&str], state: &PathBuf) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sigmaos-pomodoro"))
        .args(args)
        .env("SIGMAOS_POMO_STATE", state)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn status_without_start_errors() {
    let st = state_file("nostart");
    let _ = std::fs::remove_file(&st);
    let (ok, _, err) = run(&["status"], &st);
    assert!(!ok);
    assert!(err.contains("no timer running"));
}

#[test]
fn start_and_status() {
    let st = state_file("basic");
    let _ = std::fs::remove_file(&st);
    let (ok, out, _) = run(
        &["start", "--work", "1", "--short", "1", "--every", "2"],
        &st,
    );
    assert!(ok, "{out}");
    assert!(out.contains("started"));

    let (ok, out, _) = run(&["status"], &st);
    assert!(ok);
    assert!(out.contains("work"), "{out}");
    assert!(out.contains("remaining"), "{out}");
    let _ = std::fs::remove_file(&st);
}

#[test]
fn status_json() {
    let st = state_file("json");
    let _ = std::fs::remove_file(&st);
    run(&["start", "--work", "5"], &st);
    let (ok, out, _) = run(&["status", "--json"], &st);
    assert!(ok);
    assert!(out.contains("\"phase\":\"work\""), "{out}");
    assert!(out.contains("remaining_secs"), "{out}");
    let _ = std::fs::remove_file(&st);
}

#[test]
fn skip_transitions_phase() {
    let st = state_file("skip");
    let _ = std::fs::remove_file(&st);
    run(
        &["start", "--work", "25", "--short", "5", "--every", "4"],
        &st,
    );
    let (ok, out, _) = run(&["skip"], &st);
    assert!(ok);
    assert!(out.contains("work"), "{out}");
    assert!(out.contains("short-break"), "{out}");
    let (ok, out, _) = run(&["status"], &st);
    assert!(ok);
    assert!(out.contains("short-break"), "{out}");
    let _ = std::fs::remove_file(&st);
}

#[test]
fn stop_clears_state() {
    let st = state_file("stop");
    let _ = std::fs::remove_file(&st);
    run(&["start"], &st);
    assert!(st.exists());
    let (ok, out, _) = run(&["stop"], &st);
    assert!(ok);
    assert!(out.contains("stopped"));
    assert!(!st.exists());
    let (ok, _, _) = run(&["status"], &st);
    assert!(!ok);
}

#[test]
fn stats_accumulate_after_skip() {
    let st = state_file("stats");
    let _ = std::fs::remove_file(&st);
    run(&["start", "--work", "25", "--every", "2"], &st);
    run(&["skip"], &st); // completes work session 1
    run(&["skip"], &st); // completes short break → work 2
    let (ok, out, _) = run(&["stats"], &st);
    assert!(ok, "{out}");
    assert!(out.contains("sessions: 1"), "{out}");
    let _ = std::fs::remove_file(&st);
}

#[test]
fn phase_expiry_via_state_file() {
    // Hand-craft a state file with phase_started in the past so the
    // next command observes an expired phase and transitions.
    let st = state_file("expired");
    let _ = std::fs::remove_file(&st);
    run(
        &["start", "--work", "1", "--short", "30", "--every", "2"],
        &st,
    );
    // Rewrite phase_started to 2 minutes ago so work (60s) is expired.
    let text = std::fs::read_to_string(&st).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let forged = text
        .lines()
        .map(|l| {
            if l.starts_with("phase_started=") {
                format!("phase_started={}", now - 120)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&st, forged).unwrap();
    let (ok, _, err) = run(&["status"], &st);
    assert!(ok);
    assert!(err.contains("phase ended"), "stderr: {err}");
    let (ok, out, _) = run(&["status"], &st);
    assert!(ok);
    assert!(out.contains("short-break"), "{out}");
    let _ = std::fs::remove_file(&st);
}

#[test]
fn unknown_command_errors() {
    let st = state_file("bad");
    let (ok, _, err) = run(&["frobnicate"], &st);
    assert!(!ok);
    assert!(err.contains("unknown command"));
}
