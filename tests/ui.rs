//! The look of the human-facing commands, through the built binary: color and banner only when asked for
//! or on a capable terminal, and agent-facing output never touched.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ENV_KNOBS: [&str; 7] = ["NO_COLOR", "CLICOLOR_FORCE", "COLUMNS", "COLORTERM", "TERM", "TERM_PROGRAM", "WT_SESSION"];

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("piggy-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs piggybank with a clean color environment plus `env` (an empty value unsets), under `home` as both
/// HOME and PIGGY_HOME.
fn run(home: &Path, args: &[&str], env: &[(&str, &str)], stdin: &[u8]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_piggybank"));
    c.args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("COPILOT_HOME", home.join(".copilot"))
        .env("PIGGY_HOME", home.join("piggy"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for k in ENV_KNOBS {
        c.env_remove(k);
    }
    for (k, v) in env {
        if v.is_empty() {
            c.env_remove(k);
        } else {
            c.env(k, v);
        }
    }
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    child.wait_with_output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn transcript() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/known_model.jsonl").to_string_lossy().into_owned()
}

/// The human-facing commands that open with the banner.
fn banner_commands() -> Vec<Vec<String>> {
    [vec!["help"], vec!["stats"], vec!["bill", &transcript()], vec!["init", "claude"]]
        .iter()
        .map(|v| v.iter().map(|s| s.to_string()).collect())
        .collect()
}

const TRUECOLOR: [(&str, &str); 2] = [("CLICOLOR_FORCE", "1"), ("COLORTERM", "truecolor")];
/// The pig's outline color, #3b1d2e, as a truecolor foreground.
const PIG_OUTLINE: &str = "\x1b[38;2;59;29;46m";
const ACCENT_TRUE: &str = "38;2;238;95;134";

fn has_banner(out: &str) -> bool {
    out.contains('▀') && out.contains(&format!("piggybank v{}", env!("CARGO_PKG_VERSION")))
}

#[test]
fn piped_output_has_no_escapes_and_no_banner() {
    let h = tmp("plain");
    let mut cmds = banner_commands();
    cmds.push(vec!["reset".into(), "--all".into()]);
    for args in cmds {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run(&h, &args, &[], b"");
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        let s = text(&out.stdout);
        assert!(!s.contains('\x1b'), "{args:?}: {s}");
        assert!(!s.contains('▀') && !s.contains('▄'), "{args:?}: {s}");
    }
}

#[test]
fn forced_truecolor_shows_the_banner_in_brand_colors() {
    let h = tmp("truecolor");
    for args in banner_commands() {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let s = text(&run(&h, &args, &TRUECOLOR, b"").stdout);
        assert!(has_banner(&s), "{args:?}: {s}");
        assert!(s.contains(PIG_OUTLINE) && s.contains(ACCENT_TRUE), "{args:?}: {s}");
    }
}

#[test]
fn bare_piggybank_greets_with_the_banner() {
    let s = text(&run(&tmp("bare"), &[], &TRUECOLOR, b"").stdout);
    assert!(has_banner(&s), "{s}");
    assert!(s.contains("COMMANDS"), "{s}");
}

#[test]
fn no_color_wins_over_clicolor_force() {
    let s = text(&run(&tmp("nocolor"), &["help"], &[("CLICOLOR_FORCE", "1"), ("COLORTERM", "truecolor"), ("NO_COLOR", "1")], b"").stdout);
    assert!(!s.contains('\x1b') && !has_banner(&s), "{s}");
}

#[test]
fn clicolor_force_zero_does_not_force() {
    let s = text(&run(&tmp("force0"), &["help"], &[("CLICOLOR_FORCE", "0"), ("COLORTERM", "truecolor")], b"").stdout);
    assert!(!s.contains('\x1b'), "{s}");
}

#[test]
fn narrow_terminal_keeps_color_but_drops_the_banner() {
    let s = text(&run(&tmp("narrow"), &["help"], &[("CLICOLOR_FORCE", "1"), ("COLORTERM", "truecolor"), ("COLUMNS", "40")], b"").stdout);
    assert!(s.contains('\x1b'), "{s}");
    assert!(!has_banner(&s), "{s}");
}

#[test]
fn xterm_256_uses_palette_escapes_not_truecolor() {
    let s = text(&run(&tmp("256"), &["help"], &[("CLICOLOR_FORCE", "1"), ("TERM", "xterm-256color")], b"").stdout);
    assert!(s.contains("38;5;"), "{s}");
    assert!(!s.contains("38;2;"), "{s}");
    assert!(has_banner(&s), "{s}");
    // The pig's outline, #3b1d2e, is nearest to gray 236.
    assert!(s.contains("\x1b[38;5;236m"), "{s}");
}

#[test]
fn windows_terminal_gets_truecolor_and_the_banner() {
    let s = text(&run(&tmp("wt"), &["help"], &[("CLICOLOR_FORCE", "1"), ("WT_SESSION", "x")], b"").stdout);
    assert!(s.contains(ACCENT_TRUE) && has_banner(&s), "{s}");
}

#[test]
fn sixteen_colors_style_without_the_banner() {
    let s = text(&run(&tmp("16"), &["help"], &[("CLICOLOR_FORCE", "1"), ("TERM", "xterm")], b"").stdout);
    assert!(s.contains('\x1b') && !s.contains("38;5;") && !s.contains("38;2;"), "{s}");
    assert!(!has_banner(&s), "{s}");
    // Commands keep the pink slot (magenta in the VHS theme), apart from the dim args.
    assert!(s.contains("\x1b[35mhook") && s.contains("\x1b[90m<id>"), "{s}");
    let out = run(&tmp("16-err"), &["bogus"], &[("CLICOLOR_FORCE", "1"), ("TERM", "xterm")], b"");
    assert!(text(&out.stderr).starts_with("\x1b[35m✗ piggybank:"), "{}", text(&out.stderr));
}

#[test]
fn version_stays_one_plain_line() {
    let out = run(&tmp("version"), &["version"], &TRUECOLOR, b"");
    assert_eq!(text(&out.stdout), format!("piggybank {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn agent_facing_output_is_identical_with_color_forced() {
    let log: String = (0..60).map(|i| format!("test module::case_{i:03} ... ok\n")).collect();
    let event = serde_json::json!({
        "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "toolu_1",
        "tool_input": {"command": "cargo test"},
        "tool_response": {"stdout": log, "stderr": "", "interrupted": false, "isImage": false},
    })
    .to_string();
    let transcript = |env: &[(&str, &str)], name: &str| {
        let h = tmp(name);
        let mut outs = Vec::new();
        for _ in 0..2 {
            outs.push(run(&h, &["hook"], env, event.as_bytes()).stdout);
            outs.push(run(&h, &["filter", "--label", "cargo test"], env, log.as_bytes()).stdout);
        }
        let hooked: serde_json::Value = serde_json::from_slice(&outs[2]).unwrap();
        let marker = hooked["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
        outs.push(run(&h, &["show", &marker[6..16]], env, b"").stdout);
        outs
    };
    let plain = transcript(&[], "agent-plain");
    let forced = transcript(&TRUECOLOR, "agent-forced");
    assert_eq!(plain, forced);
    assert_eq!(text(plain.last().unwrap()), log, "show must return the Original");
}

#[test]
fn stats_formats_counts_bytes_and_gauges() {
    let h = tmp("stats");
    let piggy = h.join("piggy");
    std::fs::create_dir_all(&piggy).unwrap();
    // 4 calls, 1 hit; 9,800,000 bytes in, 6,100,000 out.
    let rows = [
        ("a", 9_000_000, 5_300_000),
        ("a", 500_000, 500_000),
        ("b", 200_000, 200_000),
        ("b", 100_000, 100_000),
    ];
    let log: String = rows.iter().map(|(k, b, a)| format!("1\t{k}\tBash\t{b}\t{a}\tt\n")).collect();
    std::fs::write(piggy.join("stats.tsv"), log).unwrap();
    let s = text(&run(&h, &["stats"], &[], b"").stdout);
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines[0].split_whitespace().collect::<Vec<_>>(), ["sessions", "2"], "{s}");
    assert_eq!(lines[1].split_whitespace().collect::<Vec<_>>(), ["calls", "4"], "{s}");
    assert!(lines[2].starts_with("hits") && lines[2].ends_with("█████░░░░░░░░░░░░░░░ 25.0%"), "{s}");
    assert!(lines[3].ends_with("9.8 MB → 6.1 MB"), "{s}");
    assert!(lines[4].starts_with("saved") && lines[4].ends_with(" 37.8%"), "{s}");
}

#[test]
fn stats_on_an_empty_store_renders_zeroes() {
    let s = text(&run(&tmp("stats-empty"), &["stats"], &[], b"").stdout);
    assert!(s.contains("calls     0") && s.contains("0 B → 0 B"), "{s}");
    assert_eq!(s.matches("░░░░░░░░░░░░░░░░░░░░ 0.0%").count(), 2, "{s}");
}

#[test]
fn stats_counts_get_thousands_separators() {
    let h = tmp("stats-big");
    let piggy = h.join("piggy");
    std::fs::create_dir_all(&piggy).unwrap();
    std::fs::write(piggy.join("stats.tsv"), "1\tk\tBash\t10\t10\tt\n".repeat(1840)).unwrap();
    let s = text(&run(&h, &["stats"], &[], b"").stdout);
    assert!(s.contains("1,840"), "{s}");
}

#[test]
fn bill_ends_with_total_and_cost_share() {
    let s = text(&run(&tmp("bill-total"), &["bill", &transcript()], &[], b"").stdout);
    assert!(s.contains("╭") && s.contains("╯"), "{s}");
    assert!(s.contains("\nTOTAL  4,900 tokens  $0.0176\n"), "{s}");
    assert!(s.trim_end().ends_with("claude-sonnet-4-6  ████████████████████ 100.0%"), "{s}");
}

#[test]
fn errors_start_with_a_cross_and_keep_exit_codes() {
    let h = tmp("errors");
    for (args, code) in [
        (&["bogus"][..], 2),
        (&["init", "nope"], 2),
        (&["bill", "/no/such/transcript.jsonl"], 1),
        (&["bill", "--price", "1,2"], 2),
    ] {
        let out = run(&h, args, &[], b"");
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        let err = text(&out.stderr);
        assert!(err.starts_with("✗ piggybank: "), "{args:?}: {err}");
        assert!(!err.contains('\x1b'), "{args:?}: {err}");
    }
}

#[test]
fn init_with_no_harness_still_opens_with_the_banner() {
    let env = [TRUECOLOR[0], TRUECOLOR[1], ("COPILOT_HOME", "")];
    let s = text(&run(&tmp("init-none"), &["init"], &env, b"").stdout);
    assert!(has_banner(&s) && s.contains("no ~/.claude or ~/.copilot found"), "{s}");
}

#[test]
fn init_reports_each_step_with_a_check() {
    let h = tmp("init-steps");
    let s = text(&run(&h, &["init", "claude"], &[], b"").stdout);
    assert!(s.contains("✓ claude hooked → ") && s.contains("✓ skill installed → "), "{s}");
    let s = text(&run(&h, &["init", "claude", "--remove"], &[], b"").stdout);
    assert!(s.contains("✓ claude unhooked → ") && s.contains("✓ skill removed → "), "{s}");
}
