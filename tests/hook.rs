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

fn stdout_of(raw: &str) -> String {
    let v: Value = serde_json::from_str(raw).unwrap();
    v["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap().to_string()
}

fn marker_id(s: &str) -> &str {
    let rest = &s[s.find("[oink#").unwrap() + 6..];
    &rest[..rest.find(':').unwrap()]
}

#[test]
fn partial_run_dedup() {
    let h = tmp("partial");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "cargo test", &log));
    // A rerun with one new failure in the middle.
    let rerun = log.replace("case_030 ... ok", "case_030 ... FAILED");
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "cargo test -q", &rerun)));
    let lines: Vec<&str> = s.split('\n').collect();
    assert_eq!(lines.len(), 3, "{s}");
    assert!(lines[0].contains("30 lines identical to earlier output of Bash `cargo test`,"), "{s}");
    assert_eq!(lines[1], "test module::case_030 ... FAILED");
    assert!(lines[2].contains("29 lines identical to earlier output of Bash `cargo test`,"), "{s}");
    let all: Vec<&str> = log.split('\n').collect();
    assert_eq!(run(&h, &["show", marker_id(lines[0])], ""), all[..30].join("\n"));
    assert_eq!(run(&h, &["show", marker_id(lines[2])], ""), all[31..].join("\n"));
}

#[test]
fn damaged_run_index_never_breaks_the_hook() {
    let h = tmp("damaged-index");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "cargo test", &log));
    // As after a crash mid-write: every state file but the output index loses its tail.
    for f in std::fs::read_dir(h.join("sessions").join("s")).unwrap().flatten() {
        if f.file_name() != "index" {
            let bytes = std::fs::read(f.path()).unwrap();
            std::fs::write(f.path(), &bytes[..bytes.len() - 3]).unwrap();
        }
    }
    let rerun = log.replace("case_030 ... ok", "case_030 ... FAILED");
    let out = run(&h, &["hook"], &claude_bash("s", "cargo test -q", &rerun));
    if !out.is_empty() {
        let s = stdout_of(&out);
        assert!(s.contains("case_030 ... FAILED"), "{s}");
    }
    let again = stdout_of(&run(&h, &["hook"], &claude_bash("s", "cargo test", &log)));
    assert_eq!(run(&h, &["show", marker_id(&again)], ""), log, "still lossless");
}

#[test]
fn run_whose_stored_bytes_differ_is_not_elided() {
    let h = tmp("run-tamper");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "cargo test", &log));
    // Same hashes in the index, different bytes in the blob.
    let blob = std::fs::read_dir(h.join("blobs")).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&blob, log.replace("module", "MODULE")).unwrap();
    let rerun = format!("{log}\ntest result: ok. 60 passed");
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "cargo test", &rerun)), "");
}

fn numbered(prefix: &str, n: std::ops::Range<usize>) -> String {
    n.map(|i| format!("{prefix} module::case_{i:03} ... ok")).collect::<Vec<_>>().join("\n")
}

#[test]
fn lines_from_different_outputs_are_not_elided() {
    let h = tmp("run-mixed");
    let (a, b) = (numbered("alpha", 0..7), numbered("bravo", 0..7));
    run(&h, &["hook"], &claude_bash("s", "a", &format!("{a}\n{}", numbered("pad-a", 0..4))));
    run(&h, &["hook"], &claude_bash("s", "b", &format!("{b}\n{}", numbered("pad-b", 0..4))));
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "c", &format!("{a}\n{b}"))), "");
}

#[test]
fn lines_in_a_different_order_are_not_elided() {
    let h = tmp("run-order");
    run(&h, &["hook"], &claude_bash("s", "a", &big_log()));
    let reversed = big_log().lines().rev().collect::<Vec<_>>().join("\n");
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "b", &reversed)), "");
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
fn tampered_blob_yields_no_marker() {
    let h = tmp("tampered");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "cargo test", &log));
    // Same id, different bytes: what a hash collision would look like on disk.
    let blob = std::fs::read_dir(h.join("blobs")).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&blob, "something else entirely").unwrap();
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "cargo test", &log)), "", "mismatch must pass through");
}

#[test]
fn reset_forgets_session() {
    let h = tmp("reset");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "x", &log));
    run(&h, &["reset", "--hook"], r#"{"session_id":"s","hook_event_name":"PreCompact"}"#);
    assert_eq!(run(&h, &["hook"], &claude_bash("s", "x", &log)), "");
}

fn agent_bash(sid: &str, agent: &str, stdout: &str) -> String {
    let mut v: Value = serde_json::from_str(&claude_bash(sid, "cargo test", stdout)).unwrap();
    v["agent_id"] = json!(agent);
    v.to_string()
}

#[test]
fn subagents_are_separate_sessions() {
    let h = tmp("agents");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s1", "cargo test", &log));
    assert_eq!(run(&h, &["hook"], &agent_bash("s1", "a1", &log)), "", "subagent never saw the parent's output");
    assert_eq!(run(&h, &["hook"], &agent_bash("s1", "a2", &log)), "", "nor a sibling's");
    assert!(run(&h, &["hook"], &agent_bash("s1", "a1", &log)).contains("[oink#"), "own repeat is a Marker");
    assert!(run(&h, &["hook"], &claude_bash("s1", "cargo test", &log)).contains("[oink#"), "main Session unaffected");
}

#[test]
fn precompact_reset_forgets_main_and_subagents_but_not_prefix_neighbours() {
    let h = tmp("reset-agents");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s1", "x", &log));
    run(&h, &["hook"], &agent_bash("s1", "a1", &log));
    run(&h, &["hook"], &claude_bash("s10", "x", &log));
    run(&h, &["hook"], &agent_bash("s10", "a1", &log));
    run(&h, &["reset", "--hook"], r#"{"session_id":"s1","hook_event_name":"PreCompact"}"#);
    assert_eq!(run(&h, &["hook"], &claude_bash("s1", "x", &log)), "", "main forgotten");
    assert_eq!(run(&h, &["hook"], &agent_bash("s1", "a1", &log)), "", "subagent forgotten");
    assert!(run(&h, &["hook"], &claude_bash("s10", "x", &log)).contains("[oink#"), "s10 kept");
    assert!(run(&h, &["hook"], &agent_bash("s10", "a1", &log)).contains("[oink#"), "s10 subagent kept");
}

#[test]
fn show_returns_original_with_ansi_and_redraws() {
    let h = tmp("show-orig");
    // Input with ANSI codes and \r progress-bar redraws
    let raw = format!(
        "\x1b[32mCompiling\x1b[0m foo v0.1.0\n10%\r50%\r100%\n{}",
        big_log()
    );
    // First sight: cleanup strips ANSI and resolves \r, so hook returns cleaned output
    let first_raw = run(&h, &["hook"], &claude_bash("s1", "cargo test", &raw));
    let first: Value = serde_json::from_str(&first_raw).unwrap();
    let first_stdout = first["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
    assert!(!first_stdout.contains("\x1b["), "ANSI should be stripped on first sight");
    assert!(!first_stdout.contains("10%"), "progress redraws should be resolved on first sight");
    // Second sight: whole-output Marker
    let out: Value = serde_json::from_str(&run(&h, &["hook"], &claude_bash("s1", "cargo test", &raw))).unwrap();
    let stdout = out["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
    assert!(stdout.starts_with("[oink#"), "must be a Marker: {stdout}");
    let id = stdout[6..16].to_string();
    // show must return the ORIGINAL bytes, including ANSI and \r
    let shown = run(&h, &["show", &id], "");
    assert_eq!(shown, raw, "show must return Original byte for byte, including ANSI and \\r");
    assert!(shown.contains("\x1b[32m"), "Original must contain ANSI codes");
    assert!(shown.contains("\r"), "Original must contain \\r redraws");
}

fn claude_read(sid: &str, path: &str, content: &str) -> String {
    json!({
        "session_id": sid, "hook_event_name": "PostToolUse", "tool_name": "Read",
        "tool_input": {"file_path": path},
        "tool_response": {"file": {"content": content}},
        "tool_use_id": "toolu_2"
    })
    .to_string()
}

#[test]
fn read_output_passthrough_then_marker() {
    let h = tmp("read-pass");
    // Read output with ANSI codes, trailing spaces, and repeated lines
    let content = "\x1b[31mline1\x1b[0m\nline2   \nline2   \nline2   \nline3\n".to_string()
        + &(0..60).map(|i| format!("code line {i}")).collect::<Vec<_>>().join("\n");
    // First sight: passes through UNCHANGED (no cleanup for Read tools)
    let first = run(&h, &["hook"], &claude_read("s1", "/foo.rs", &content));
    assert_eq!(first, "", "Read output must not be modified on first sight");
    // Second sight: becomes whole-output Marker
    let second_raw = run(&h, &["hook"], &claude_read("s1", "/foo.rs", &content));
    let second: Value = serde_json::from_str(&second_raw).unwrap();
    let out_content = second["hookSpecificOutput"]["updatedToolOutput"]["file"]["content"].as_str().unwrap();
    assert!(out_content.starts_with("[oink#"), "Read repeat must become a Marker: {out_content}");
    // Extract id and verify show returns Original
    let id = out_content[6..16].to_string();
    let shown = run(&h, &["show", &id], "");
    assert_eq!(shown, content, "show must return Original Read content byte for byte");
    assert!(shown.contains("\x1b[31m"), "Original must preserve ANSI");
    assert!(shown.contains("line2   \nline2   \nline2   "), "Original must preserve repeated lines and trailing spaces");
}

#[test]
fn run_marker_show_returns_the_exact_block() {
    let h = tmp("run-show");
    // ANSI, trailing spaces, a blank line and repeats: all things cleanup would remove.
    let block = (0..10)
        .map(|i| format!("\x1b[32mtest\x1b[0m case_{i:03} ... ok   "))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n\nwarn: unused\nwarn: unused\nwarn: unused";
    let first = format!("first run header\n{block}\nfirst run footer");
    run(&h, &["hook"], &claude_bash("s", "cargo test", &first));
    let second = format!("second header\n{block}\nsecond footer");
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "cargo test", &second)));
    assert!(s.starts_with("second header\n[oink#") && s.ends_with("\nsecond footer"), "{s}");
    assert_eq!(run(&h, &["show", marker_id(&s)], ""), block);
}

#[test]
fn sub_threshold_output_left_untouched() {
    let h = tmp("sub-thresh");
    // Short output with ANSI codes - under 256 bytes even with ANSI
    let short = "\x1b[32mok\x1b[0m: 3 tests passed";
    let out = run(&h, &["hook"], &claude_bash("s1", "cargo test", short));
    // Sub-threshold output must be left untouched (no cleanup at all)
    assert_eq!(out, "", "sub-threshold output must not be modified");
}

#[test]
fn repeat_collapse_marker_carries_id() {
    let h = tmp("repeat-id");
    // Input large enough to pass min_bytes, with repeated lines that trigger collapse_repeats
    let repeated = "warn: unused variable `x`";
    let input = format!(
        "Compiling foo v0.1.0\n{}\n{}\ntest result: ok",
        // 60 repetitions to make it large and trigger the repeat collapse
        (0..60).map(|_| repeated).collect::<Vec<_>>().join("\n"),
        (0..10).map(|i| format!("test case_{i:03} ... ok")).collect::<Vec<_>>().join("\n"),
    );
    let out_raw = run(&h, &["hook"], &claude_bash("s1", "cargo test", &input));
    // The hook should return a modified output with the collapse marker
    let out: Value = serde_json::from_str(&out_raw).unwrap();
    let stdout = out["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
    // The repeat collapse marker must have the [oink#id: ...] form
    assert!(
        stdout.contains("[oink#") && stdout.contains("repeated"),
        "repeat collapse marker must carry an id: {stdout}"
    );
    // Extract the id
    let marker_pos = stdout.find("[oink#").unwrap();
    let id_start = marker_pos + 6;
    let id_end = stdout[id_start..].find(':').unwrap() + id_start;
    let marker_id = &stdout[id_start..id_end];
    // show must resolve to the whole Original
    let shown = run(&h, &["show", marker_id], "");
    assert_eq!(shown, input, "show must return the whole Original for repeat collapse markers");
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
