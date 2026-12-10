mod bill;
mod dedup;
mod hook;
mod init;
mod store;
mod ui;

use std::io::{Read, Write};

const SUMMARY: &str = "piggybank: lossless dedup of agent tool output, to cut token bills";

/// (command, args, description lines), in help order.
const COMMANDS: &[(&str, &str, &[&str])] = &[
    ("hook", "", &["PostToolUse hook (Claude Code, Copilot): JSON on stdin"]),
    ("filter", "[--session S] [--label L]", &["plain text stdin -> stdout, for any other harness"]),
    ("show", "<id>", &["print the full text behind a [oink#id] marker"]),
    ("stats", "", &["hook activity: sessions, calls, hits, bytes"]),
    ("bill", "[FILE...]", &["real cost from Claude Code transcripts", "--price I,CW,CR,O  override per-1M-token prices"]),
    ("reset", "[--hook | --session S | --all]", &["forget what a session has seen (after compaction)"]),
    (
        "init",
        "[claude|copilot|all|auto] [--project] [--remove]",
        &["wire hooks and the skill into your harness", "(Copilot support is experimental)"],
    ),
    ("version", "", &[]),
];

const ENV: &str = "PIGGY_OFF=1  PIGGY_MIN_BYTES=256  PIGGY_RUN=8  PIGGY_IDLE_MIN=60  PIGGY_HOME=<dir>";

fn usage(t: &ui::Term, banner: bool) -> String {
    const COL: usize = 36;
    let head = |s: &str| format!("{}\n", t.bold(ui::GOLD, s));
    let mut out = if banner { t.banner() } else { String::new() };
    out += &format!("{}\n\n", t.paint(ui::CREAM, SUMMARY));
    out += &head("USAGE");
    out += &format!("  piggybank {}\n\n", t.paint(ui::DIM, "<command> [args]"));
    out += &head("COMMANDS");
    for (cmd, args, desc) in COMMANDS {
        let plain = if args.is_empty() { cmd.to_string() } else { format!("{cmd} {args}") };
        out += &format!("  {}", t.paint(ui::ACCENT, cmd));
        if !args.is_empty() {
            out += &format!(" {}", t.paint(ui::GOLD, args));
        }
        let mut desc = desc.iter();
        if plain.len() + 2 < COL {
            if let Some(d) = desc.next() {
                out += &format!("{}{}", " ".repeat(COL - 2 - plain.len()), t.paint(ui::CREAM, d));
            }
        }
        out.push('\n');
        for d in desc {
            out += &format!("{}{}\n", " ".repeat(COL), t.paint(ui::CREAM, d));
        }
    }
    out += &format!("\n{}  {}\n", head("ENV"), t.paint(ui::DIM, ENV));
    out
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn stdin_string() -> String {
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    s
}

fn filter(args: &[String]) -> i32 {
    let session = flag(args, "--session")
        .or_else(|| std::env::var("PIGGY_SESSION").ok())
        .unwrap_or_else(|| "default".into());
    let label = flag(args, "--label").unwrap_or_else(|| "a command".into());
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let key = store::session_key(&session, None);
    // Only UTF-8 text is deduplicated; anything else passes through byte for byte.
    let new = std::str::from_utf8(&bytes).ok().and_then(|input| {
        let mut sess = store::Session::open(&key).ok()?;
        dedup::process(&mut sess, &label, input, &dedup::Config::for_tool(&label))
    });
    let out = new.as_ref().map_or(&bytes[..], |s| s.as_bytes());
    store::log_stat(&key, &label, "", bytes.len(), out.len());
    let _ = std::io::stdout().write_all(out);
    0
}

fn show(args: &[String]) -> i32 {
    match args.first().and_then(|id| store::get_blob(id.trim_start_matches("oink#"))) {
        Some(t) => {
            print!("{t}");
            0
        }
        None => {
            eprintln!("piggybank: no stored output for that id");
            1
        }
    }
}

fn stats() -> i32 {
    let (mut calls, mut hits, mut before, mut after) = (0u64, 0u64, 0u64, 0u64);
    let mut sessions = std::collections::HashSet::new();
    for r in store::read_log() {
        calls += 1;
        before += r.before;
        after += r.after;
        if r.after < r.before {
            hits += 1;
        }
        sessions.insert(r.key);
    }
    let t = ui::out();
    let saved = before.saturating_sub(after);
    // Both gauges start in the same column.
    let w = ui::count(hits).len().max(ui::bytes(saved).len());
    print!(
        "{}{}",
        t.banner(),
        t.pairs(&[
            ("sessions", t.paint(ui::CREAM, ui::count(sessions.len() as u64))),
            ("calls", t.paint(ui::CREAM, ui::count(calls))),
            ("hits", format!("{}  {}", t.paint(ui::CREAM, format!("{:<w$}", ui::count(hits))), t.gauge(hits as f64, calls as f64))),
            ("bytes", t.paint(ui::CREAM, format!("{} → {}", ui::bytes(before), ui::bytes(after)))),
            ("saved", format!("{}  {}", t.paint(ui::CREAM, format!("{:<w$}", ui::bytes(saved))), t.gauge(saved as f64, before as f64))),
        ])
    );
    0
}

fn reset(args: &[String]) -> i32 {
    let t = ui::out();
    if args.iter().any(|a| a == "--all") {
        store::reset_all();
        println!("{}", t.done("forgot every session", store::root().display()));
    } else if args.iter().any(|a| a == "--hook") {
        let v: serde_json::Value = serde_json::from_str(&stdin_string()).unwrap_or_default();
        let sid = ["session_id", "sessionId"]
            .iter()
            .find_map(|k| v.get(*k).and_then(|s| s.as_str()))
            .unwrap_or("default");
        // A PreCompact hook: whatever it prints goes to the harness, so print nothing.
        store::reset_session(sid);
    } else {
        let session = flag(args, "--session").unwrap_or_else(|| "default".into());
        store::reset_session(&session);
        println!("{}", t.done("forgot session", &session));
    }
    0
}

fn bill_cmd(args: &[String]) -> i32 {
    let mut price = None;
    let mut paths = Vec::new();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        if a != "--price" {
            paths.push(std::path::PathBuf::from(a));
            continue;
        }
        let value = args.next().map_or("", String::as_str);
        price = bill::parse_price_override(value);
        if price.is_none() {
            ui::error(format!("bill: --price needs 4 or 5 comma-separated prices, got `{value}`"));
            return 2;
        }
    }
    if paths.is_empty() {
        paths = bill::default_transcript_paths();
    }
    bill::print_bill(&paths, price.as_ref())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "help".into());
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    let code = match cmd.as_str() {
        "hook" => {
            hook::run();
            0
        }
        "filter" => filter(rest),
        "show" => show(rest),
        "stats" => stats(),
        "bill" => bill_cmd(rest),
        "reset" => reset(rest),
        "init" => init::run(rest),
        "version" | "--version" | "-V" => {
            println!("piggybank {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "help" | "--help" | "-h" => {
            print!("{}", usage(ui::out(), true));
            0
        }
        other => {
            ui::error(format!("unknown command '{other}'"));
            eprint!("\n{}", usage(ui::err(), false));
            2
        }
    };
    std::process::exit(code);
}
