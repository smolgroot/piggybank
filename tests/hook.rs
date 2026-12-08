use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(home: &std::path::Path, args: &[&str], stdin: &str) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .args(args)
        .env("PIGGY_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap()
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("piggy-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn big_log() -> String {
    (0..60).map(|i| format!("test module::case_{i:03} ... ok")).collect::<Vec<_>>().join("\n")
}

fn claude_bash(sid: &str, cmd: &str, stdout: &str) -> String {
    json!({
        "session_id": sid, "hook_event_name": "PostToolUse", "tool_name": "Bash",
        "tool_input": {"command": cmd},
        "tool_response": {"stdout": stdout, "stderr": "", "interrupted": false, "isImage": false},
        "tool_use_id": "toolu_1"
    })
    .to_string()
}

#[test]
fn claude_exact_dedup_keeps_shape_and_is_recoverable() {
    let h = tmp("claude");
    let log = big_log();
    assert_eq!(run(&h, &["hook"], &claude_bash("s1", "cargo test", &log)), "", "first sight passes through");
    let out: Value = serde_json::from_str(&run(&h, &["hook"], &claude_bash("s1", "cargo test", &log))).unwrap();
    let upd = &out["hookSpecificOutput"]["updatedToolOutput"];
    assert_eq!(upd["interrupted"], false, "Bash shape preserved");
    let stdout = upd["stdout"].as_str().unwrap();
    assert!(stdout.starts_with("[oink#") && stdout.contains("cargo test"), "{stdout}");
    let id = stdout[6..16].to_string();
    assert_eq!(run(&h, &["show", &id], ""), log, "lossless");
    // other session: no dedup
    assert_eq!(run(&h, &["hook"], &claude_bash("s2", "cargo test", &log)), "");
}

#[test]
fn partial_run_dedup() {
    let h = tmp("partial");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "cargo test", &log));
    let rerun = format!("Compiling foo v0.1.0\n{log}\ntest result: ok. 60 passed");
    let out: Value = serde_json::from_str(&run(&h, &["hook"], &claude_bash("s", "cargo test", &rerun))).unwrap();
    let s = out["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
    assert!(s.starts_with("Compiling foo") && s.contains("60 lines identical") && s.ends_with("60 passed"), "{s}");
}

#[test]
fn copilot_modified_result() {
    let h = tmp("copilot");
    let ev = json!({
        "sessionId": "c1", "timestamp": 1, "cwd": "/x", "toolName": "bash",
        "toolArgs": "{\"command\":\"npm test\"}",
        "toolResult": {"resultType": "success", "textResultForLlm": big_log()}
    })
    .to_string();
    assert_eq!(run(&h, &["hook"], &ev), "");
    let out: Value = serde_json::from_str(&run(&h, &["hook"], &ev)).unwrap();
    assert_eq!(out["modifiedResult"]["resultType"], "success");
    assert!(out["modifiedResult"]["textResultForLlm"].as_str().unwrap().contains("npm test"));
}

#[test]
fn edits_and_garbage_are_ignored() {
    let h = tmp("skip");
    let ev = json!({"session_id":"s","tool_name":"Edit","tool_input":{},"tool_response":{"content": big_log()}}).to_string();
    run(&h, &["hook"], &ev);
    assert_eq!(run(&h, &["hook"], &ev), "");
    assert_eq!(run(&h, &["hook"], "not json"), "");
}

#[test]
fn reset_forgets_session() {
    let h = tmp("reset");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "x", &log));
    run(&h, &["reset", "--hook"], r#"{"session_id":"s","hook_event_name":"PreCompact"}"#);
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "x", &log)), "");
}

#[test]
fn idle_gap_forgets_session() {
    let h = tmp("idle");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "x", &log));
    let idx = h.join("sessions").join("s").join("index");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
    std::fs::OpenOptions::new().append(true).open(&idx).unwrap().set_modified(old).unwrap();
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "x", &log)), "", "stale session must not dedup");
}
