use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(home: &std::path::Path, args: &[&str], stdin: &str) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .env_remove("CLICOLOR_FORCE")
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
        "{}{}",
        "\x1b[32mCompiling\x1b[0m foo v0.1.0\n10%\r50%\r100%\n".repeat(8),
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
    // ANSI, trailing spaces, a blank line and repeats: too few to be worth cleaning, so the
    // model sees them verbatim and a later Run may include them.
    let block = (0..10).map(|i| format!("test case_{i:03} ... ok")).collect::<Vec<_>>().join("\n")
        + "\n\x1b[32mtest\x1b[0m done   \n\nwarn: unused\nwarn: unused\nwarn: unused";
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

/// Hook log rows without their timestamp.
fn log_rows(home: &std::path::Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(home.join("stats.tsv"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split('\t').skip(1).map(String::from).collect())
        .collect()
}

#[test]
fn unchanged_output_is_logged_with_tool_use_id() {
    let h = tmp("log-unchanged");
    assert_eq!(run(&h, &["hook"], &claude_bash("s1", "echo hi", "hi")), "");
    assert_eq!(log_rows(&h), [["s1", "Bash", "2", "2", "toolu_1"]]);
}

#[test]
fn skipped_tool_is_logged() {
    let h = tmp("log-skip");
    let ev = json!({"session_id":"s","tool_name":"Edit","tool_input":{},"tool_use_id":"toolu_3",
        "tool_response":{"content": big_log()}})
    .to_string();
    let n = big_log().len().to_string();
    assert_eq!(run(&h, &["hook"], &ev), "");
    assert_eq!(run(&h, &["hook"], &ev), "", "skipped tools are never deduped");
    let row = ["s", "Edit", &n, &n, "toolu_3"];
    assert_eq!(log_rows(&h), [row, row]);
}

#[test]
fn event_without_tool_response_is_logged() {
    let h = tmp("log-noresp");
    let ev = json!({"session_id":"s","hook_event_name":"PostToolUse","tool_name":"Bash","tool_use_id":"toolu_4"}).to_string();
    assert_eq!(run(&h, &["hook"], &ev), "");
    assert_eq!(log_rows(&h), [["s", "Bash", "0", "0", "toolu_4"]]);
}

#[test]
fn copilot_events_are_logged_without_tool_use_id() {
    let h = tmp("log-copilot");
    let ev = |tool: &str, result: &str| {
        json!({"sessionId":"c1","toolName":tool,"toolArgs":"{}",
            "toolResult":{"resultType":result,"textResultForLlm":"hello"}})
        .to_string()
    };
    run(&h, &["hook"], &ev("bash", "success"));
    run(&h, &["hook"], &ev("edit", "success"));
    run(&h, &["hook"], &ev("bash", "failure"));
    assert_eq!(
        log_rows(&h),
        [
            ["c1", "bash", "5", "5", ""],
            ["c1", "edit", "5", "5", ""],
            ["c1", "bash", "5", "5", ""],
        ]
    );
}

#[test]
fn stats_reports_activity_without_savings_claims() {
    let h = tmp("stats");
    let log = big_log();
    run(&h, &["hook"], &claude_bash("s1", "cargo test", &log));
    run(&h, &["hook"], &claude_bash("s1", "cargo test", &log));
    run(&h, &["hook"], &claude_bash("s2", "echo hi", "hi"));
    let out = run(&h, &["stats"], "");
    let fields: Vec<Vec<&str>> = out.lines().map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(fields[0], ["sessions", "2"]);
    assert_eq!(fields[1], ["calls", "3"]);
    assert_eq!(fields[2][..2], ["hits", "1"]);
    assert_eq!(fields[2][3], "33.3%", "{out}");
    assert_eq!(fields[3][..3], ["bytes", "3.5", "KB"]);
    assert_eq!(fields[4][0], "saved");
    assert_eq!(fields.len(), 5, "{out}");
    assert!(!out.contains("token") && !out.contains('$'), "{out}");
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

/// Feed the same big output twice and say whether the second one was changed.
fn dedups(home: &std::path::Path, tool: &str) -> bool {
    let event = json!({
        // "Bash" and "bash" must not share state on a case-insensitive filesystem.
        "session_id": format!("{tool}-{}", tool.starts_with(char::is_lowercase)), "tool_name": tool, "tool_use_id": "toolu_1",
        "tool_input": {}, "tool_response": {"content": big_log()}
    })
    .to_string();
    assert_eq!(run(home, &["hook"], &event), "", "{tool}: first sight");
    !run(home, &["hook"], &event).is_empty()
}

#[test]
fn only_allowlisted_claude_tools_are_changed_but_every_tool_is_logged() {
    let h = tmp("allowlist");
    for tool in ["Bash", "Read", "Grep", "Glob", "WebFetch", "WebSearch", "Task", "Agent", "mcp__s__t"] {
        assert!(dedups(&h, tool), "{tool} should be deduped");
    }
    for tool in ["Skill", "BashOutput", "ToolSearch", "Edit"] {
        assert!(!dedups(&h, tool), "{tool} should be left alone");
        let log = std::fs::read_to_string(h.join("stats.tsv")).unwrap();
        assert_eq!(log.matches(&format!("\t{tool}\t")).count(), 2, "{tool}: {log}");
    }
    // Copilot's tool names are lowercase and the Claude allowlist does not apply to them.
    for tool in ["bash", "view", "powershell"] {
        assert!(dedups(&h, tool), "{tool} should be deduped");
    }
}

#[test]
fn filter_passes_non_utf8_through_byte_for_byte() {
    let h = tmp("filter-bytes");
    let mut input = b"latin-1 caf\xe9 \x1b[32m\xff\x00\r\n".repeat(40);
    input.push(0x80);
    for sight in ["first", "repeat"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_piggybank"))
            .arg("filter")
            .env("PIGGY_HOME", &h)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(&input).unwrap();
        assert_eq!(c.wait_with_output().unwrap().stdout, input, "{sight}");
    }
}

#[test]
fn init_leaves_a_non_utf8_settings_file_alone() {
    let h = tmp("init-bytes");
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    let settings = b"{\"note\": \"caf\xe9\"}";
    std::fs::write(h.join(".claude/settings.json"), settings).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .args(["init", "claude"])
        .env("HOME", &h)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
    assert_eq!(std::fs::read(h.join(".claude/settings.json")).unwrap(), settings);
}

/// 20 distinct lines, each wrapped in `before` and `after`.
fn wrapped(before: &str, after: &str) -> String {
    (0..20).map(|i| format!("{before}test module::case_{i:03} ... ok{after}\n")).collect()
}

#[test]
fn every_kind_of_cleanup_leaves_a_marker_for_the_original() {
    let cases = [
        ("ansi", wrapped("\x1b[32m", "\x1b[0m")),
        ("redraw", wrapped("downloading 10%\rdownloading 50%\r", "")),
        ("trailing", wrapped("", "          ")),
        // One byte per line, so it takes many lines to outweigh a Marker.
        ("crlf", wrapped("", "\r").repeat(10)),
    ];
    for (name, raw) in cases {
        let h = tmp(&format!("cleanup-{name}"));
        let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "x", &raw)));
        assert!(s.len() < raw.len(), "{name}: {s}");
        assert!(!s.contains('\x1b') && !s.contains('\r'), "{name}: {s}");
        assert_eq!(run(&h, &["show", marker_id(&s)], ""), raw, "{name}");
    }
}

#[test]
fn cleanup_that_would_not_shorten_leaves_the_original_alone() {
    let log = big_log();
    for (name, raw) in [
        ("one-escape", format!("\x1b[1m{log}\x1b[0m")),
        ("few-repeats", format!("{log}\nx\nx\nx")),
    ] {
        let h = tmp(&format!("no-gain-{name}"));
        assert_eq!(run(&h, &["hook"], &claude_bash("s", "x", &raw)), "", "{name}");
    }
}

#[test]
fn an_unterminated_escape_never_swallows_lines() {
    let h = tmp("osc");
    let raw = format!("\x1b]0;title\n{}", wrapped("\x1b[32m", "\x1b[0m"));
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "x", &raw)));
    assert!(s.contains("case_000") && s.contains("case_019"), "{s}");
}

#[test]
fn a_run_never_claims_lines_that_cleanup_altered() {
    let h = tmp("run-cleaned");
    let altered = wrapped("\x1b[32m", "\x1b[0m");
    run(&h, &["hook"], &claude_bash("s", "a", &altered));
    // The model never saw these escape codes, so the same bytes again are not "in context".
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "b", &format!("{altered}one more line here"))));
    assert!(!s.contains("lines identical"), "{s}");
}

#[test]
fn a_run_never_claims_lines_that_were_elided() {
    let h = tmp("run-elided");
    let shared = numbered("shared", 0..20);
    run(&h, &["hook"], &claude_bash("s", "first", &shared));
    let second = format!("{}\n{shared}", numbered("fresh", 0..10));
    run(&h, &["hook"], &claude_bash("s", "second", &second));
    // `shared` was a Marker in "second", so only "first" showed it.
    let third = format!("{second}\nthe end of the third");
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "third", &third)));
    assert!(s.contains("10 lines identical to earlier output of Bash `second`,"), "{s}");
    assert!(s.contains("20 lines identical to earlier output of Bash `first`,"), "{s}");
}

#[test]
fn a_run_never_claims_collapsed_lines() {
    let h = tmp("run-collapsed");
    let repeats = "warning: unused variable\n".repeat(20);
    run(&h, &["hook"], &claude_bash("s", "a", &repeats));
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "b", &format!("{repeats}done at last"))));
    assert!(!s.contains("lines identical"), "{s}");
}

#[test]
fn a_repeat_of_shortened_output_does_not_claim_the_full_text_is_in_context() {
    let h = tmp("repeat-shortened");
    let raw = wrapped("\x1b[32m", "\x1b[0m");
    run(&h, &["hook"], &claude_bash("s", "cargo test", &raw));
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "cargo test", &raw)));
    assert!(s.contains("identical to earlier output of Bash `cargo test`, which was shown shortened."), "{s}");
    assert!(!s.contains("in context"), "{s}");
    assert_eq!(run(&h, &["show", marker_id(&s)], ""), raw);

    let log = big_log();
    run(&h, &["hook"], &claude_bash("s", "ls", &log));
    let s = stdout_of(&run(&h, &["hook"], &claude_bash("s", "ls", &log)));
    assert!(s.contains("already in context"), "shown verbatim: {s}");
}

#[test]
fn help_labels_copilot_experimental() {
    let out = run(&tmp("help"), &["help"], "");
    let init = &out[out.find("  init ").unwrap()..out.find("  version").unwrap()];
    assert!(init.contains("Copilot support is experimental"), "{init}");
}

#[test]
fn init_claude_hooks_every_tool() {
    let h = tmp("init-matcher");
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    let old = json!({"hooks": {"PostToolUse": [
        {"matcher": "Bash|Task", "hooks": [{"type": "command", "command": "/x/piggybank hook"}]}
    ]}});
    std::fs::write(h.join(".claude/settings.json"), old.to_string()).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .args(["init", "claude"])
        .env("HOME", &h)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let v: Value = serde_json::from_str(&std::fs::read_to_string(h.join(".claude/settings.json")).unwrap()).unwrap();
    let groups = v["hooks"]["PostToolUse"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "old group replaced: {v}");
    assert!(groups[0].get("matcher").is_none(), "no matcher means all tools: {v}");
}
