use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

fn run_bill(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        // An inherited CLICOLOR_FORCE would style what these assertions read.
        .env_remove("CLICOLOR_FORCE")
        .arg("bill")
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

/// The cells after the model name on the first table row whose name starts with `name`.
fn row(stdout: &str, name: &str) -> Vec<String> {
    let line = stdout
        .lines()
        .find(|l| l.strip_prefix("│ ").is_some_and(|l| l.starts_with(name)))
        .unwrap_or_else(|| panic!("no row for {name}: {stdout}"));
    line.split('│').map(str::trim).filter(|c| !c.is_empty()).skip(1).map(String::from).collect()
}

#[test]
fn bill_known_model_shows_tokens_and_dollars() {
    let (stdout, _, code) = run_bill(&[fixture("known_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    // msg_001 (counted once due to dedup) + msg_002:
    // 3000 input, 500 total cache-write (300+200 from msg_001), 1000 cache-read, 400 output
    assert!(row(&stdout, "claude-sonnet-4-6")[..4] == ["3,000", "500", "1,000", "400"], "stdout: {stdout}");
    // Should have a dollar amount (sonnet 4.6 pricing with TTL-split cache writes)
    assert!(stdout.contains("$0.017"), "stdout: {stdout}");
    assert!(stdout.contains("claude-sonnet-4-6"), "stdout: {stdout}");
}

#[test]
fn bill_deduplicates_message_ids() {
    // known_model.jsonl has msg_001 on two lines. Without dedup, input would be 4000.
    // With dedup, it should be 3000 (msg_001: 1000 + msg_002: 2000).
    let (stdout, _, _) = run_bill(&[fixture("known_model.jsonl").to_str().unwrap()]);
    assert!(row(&stdout, "claude-sonnet-4-6")[..4] == ["3,000", "500", "1,000", "400"], "dedup failed, stdout: {stdout}");
    // 4000 would appear if dedup is broken
    assert!(!stdout.contains("4,000"), "dedup not working, stdout: {stdout}");
}

#[test]
fn bill_unknown_model_shows_unpriced() {
    let (stdout, _, code) = run_bill(&[fixture("unknown_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(row(&stdout, "claude-future-7"), ["500", "100", "50", "75", "unpriced"], "stdout: {stdout}");
    assert!(stdout.contains("claude-future-7"), "stdout: {stdout}");
}

#[test]
fn bill_malformed_lines_skipped() {
    let (stdout, _, code) = run_bill(&[fixture("malformed.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    // Only the one valid line should contribute
    let r = row(&stdout, "claude");
    assert!(r[0] == "1,000" && r[3] == "200", "stdout: {stdout}");
}

#[test]
fn bill_price_override_changes_dollars_not_tokens() {
    let path = fixture("known_model.jsonl");
    let p = path.to_str().unwrap();
    let (default_out, _, _) = run_bill(&[p]);
    let (override_out, _, _) = run_bill(&[p, "--price", "10,10,10,10"]);

    // Tokens must be the same in both
    assert_eq!(row(&default_out, "claude")[..4], row(&override_out, "claude")[..4]);
    assert_eq!(row(&override_out, "claude")[0], "3,000", "override: {override_out}");

    // Override cost: (3000+300+200+1000+400) * 10 / 1e6 = 0.049
    assert!(override_out.contains("$0.0490"), "override: {override_out}");
    // Default cost is different
    assert!(!default_out.contains("$0.0490"), "default should differ: {default_out}");
}

#[test]
fn bill_no_files_prints_error() {
    let tmp = std::env::temp_dir().join(format!("piggy-bill-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .env_remove("CLICOLOR_FORCE")
        .arg("bill")
        .env("HOME", &tmp)
        .env("PIGGY_HOME", tmp.join("piggy"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "stdout: {}", String::from_utf8_lossy(&out.stdout));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "✗ piggybank: bill: no transcript files found\n"
    );
}

#[test]
fn bill_multi_model_shows_both() {
    let (stdout, _, code) = run_bill(&[fixture("multi_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("claude-sonnet-4-6"), "stdout: {stdout}");
    assert!(stdout.contains("claude-opus-5-5"), "stdout: {stdout}");
}

#[test]
fn bill_in_usage_text() {
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .env_remove("CLICOLOR_FORCE")
        .arg("help")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("  bill [FILE...]"), "usage should mention bill: {stdout}");
}

#[test]
fn bill_default_discovery_maps_session_keys_to_transcripts_once() {
    let tmp = std::env::temp_dir().join(format!("piggy-bill-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let project = tmp.join(".claude").join("projects").join("p");
    let write = |rel: &str, input: u64| {
        let path = project.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = format!(
            r#"{{"message":{{"id":"msg_{input}","model":"claude-sonnet-4-6","usage":{{"input_tokens":{input}}}}}}}"#
        );
        std::fs::write(path, line).unwrap();
    };
    // Seen as main and subagent; seen only as a subagent; an id that had to be altered.
    write("both.jsonl", 1);
    write("both/subagents/agent-a1.jsonl", 20);
    write("subonly.jsonl", 300);
    write("dotted.id.jsonl", 4000);
    write("unrelated.jsonl", 50000);
    // Workflow subagents sit deeper; their journal is not a transcript.
    write("both/subagents/workflows/wf_1/agent-a3.jsonl", 600000);
    write("both/subagents/workflows/wf_1/journal.jsonl", 7000000);

    // Keys as the hook writes them, taken from a real run rather than spelled by hand.
    let piggy = tmp.join("piggy");
    let big: String = (0..400).map(|i| format!("line number {i} of the output\n")).collect();
    for (sid, agent) in [("both", None), ("both", Some("a1")), ("subonly", Some("a2")), ("dotted.id", None)] {
        let mut event = serde_json::json!({
            "hook_event_name": "PostToolUse",
            "session_id": sid,
            "tool_name": "Bash",
            "tool_input": {"command": "x"},
            "tool_response": {"stdout": big, "stderr": "", "interrupted": false, "isImage": false},
        });
        if let Some(a) = agent {
            event["agent_id"] = a.into();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_piggybank"))
            .arg("hook")
            .env("PIGGY_HOME", &piggy)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), event.to_string().as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    }
    let stats = std::fs::read_to_string(piggy.join("stats.tsv")).unwrap();
    for key in ["\tboth\t", "\tboth.a1\t", "\tsubonly.a2\t", "\tdottedid~"] {
        assert!(stats.contains(key), "missing {key:?} in stats: {stats}");
    }

    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .env_remove("CLICOLOR_FORCE")
        .arg("bill")
        .env("HOME", &tmp)
        .env("PIGGY_HOME", &piggy)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    // Three conversations: subagent transcripts are rolled up under their parent.
    assert_eq!(stdout.matches("--- conversation").count(), 3, "stdout: {stdout}");
    assert!(!stdout.contains("session"), "stdout: {stdout}");
    let both = stdout.split("--- conversation").find(|b| b.starts_with(" p/both\n")).unwrap();
    assert!(both.contains("includes 2 subagent transcripts"), "stdout: {stdout}");
    assert_eq!(row(both, "total")[0], "600,021", "stdout: {stdout}");
    assert!(stdout.contains("TOTAL  604,321 tokens"), "stdout: {stdout}");
}

/// Run the real hook for each id, then `bill` on the fixture against that hook log.
fn bill_after_hooking(name: &str, ids: &[&str]) -> String {
    let piggy = std::env::temp_dir().join(format!("piggy-bill-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&piggy);
    for id in ids {
        let event = serde_json::json!({
            "session_id": "s", "tool_name": "Bash", "tool_use_id": id,
            "tool_response": {"stdout": "ok"},
        });
        let mut child = Command::new(env!("CARGO_BIN_EXE_piggybank"))
            .arg("hook")
            .env("PIGGY_HOME", &piggy)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), event.to_string().as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    }
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .env_remove("CLICOLOR_FORCE")
        .arg("bill")
        .arg(fixture("never_ran.jsonl"))
        .env("PIGGY_HOME", &piggy)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&piggy);
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn bill_lists_exactly_the_call_missing_from_the_hook_log() {
    // toolu_failed (is_error) and toolu_pending (no result) never reach PostToolUse.
    let out = bill_after_hooking("missed", &["toolu_logged"]);
    assert!(out.contains("never ran: 1\n  toolu_missed Skill\n"), "{out}");
    for id in ["toolu_logged", "toolu_failed", "toolu_pending"] {
        assert!(!out.contains(id), "{id}: {out}");
    }
}

#[test]
fn bill_reports_none_missing_when_every_call_was_logged() {
    let out = bill_after_hooking("all", &["toolu_logged", "toolu_missed"]);
    assert!(out.contains("never ran: none\n"), "{out}");
    assert!(!out.contains("toolu_"), "{out}");
}

#[test]
fn bill_unreadable_path_is_an_error() {
    let good = fixture("known_model.jsonl");
    let dir = fixture("");
    for bad in ["/no/such/transcript.jsonl", dir.to_str().unwrap()] {
        let (stdout, stderr, code) = run_bill(&[good.to_str().unwrap(), bad]);
        assert_ne!(code, 0, "{bad}");
        assert!(stderr.contains(bad), "{bad}: {stderr}");
        assert!(stdout.is_empty(), "no partial bill: {stdout}");
    }
}

#[test]
fn bill_bad_price_is_an_error() {
    let path = fixture("known_model.jsonl");
    let p = path.to_str().unwrap();
    for args in [&["--price", "3,4", p][..], &["--price", "a,b,c,d", p], &["--price", "nan,1,1,1", p], &[p, "--price"]] {
        let (stdout, stderr, code) = run_bill(args);
        assert_ne!(code, 0, "{args:?}");
        assert!(stderr.contains("--price"), "{args:?}: {stderr}");
        assert!(stdout.is_empty(), "{args:?}: {stdout}");
    }
}
