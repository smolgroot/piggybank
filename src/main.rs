mod bill;
mod dedup;
mod hook;
mod init;
mod store;

use std::io::Read;

const USAGE: &str = "piggybank: lossless dedup of agent tool output, to cut token bills

USAGE
  piggybank hook                    PostToolUse hook (Claude Code, Copilot): JSON on stdin
  piggybank filter [--session S] [--label L]
                               plain text stdin -> stdout, for any other harness
  piggybank show <id>               print the full text behind a [oink#id] marker
  piggybank stats [--price USD]     savings so far (USD per 1M input tokens, default 3)
  piggybank bill [FILE...]          real cost from Claude Code transcripts
                               --price I,CW,CR,O  override per-1M-token prices
  piggybank reset [--hook | --session S | --all]
                               forget what a session has piggybank (after compaction)
  piggybank init [claude|copilot|all|auto] [--project] [--remove]
                               wire hooks and the skill into your harness
  piggybank version

ENV  PIGGY_OFF=1  PIGGY_MIN_BYTES=256  PIGGY_RUN=8  PIGGY_IDLE_MIN=60  PIGGY_HOME=<dir>
";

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
    let input = stdin_string();
    let key = store::session_key(&session, None);
    let Ok(mut sess) = store::Session::open(&key) else {
        print!("{input}");
        return 0;
    };
    let cfg = dedup::Config::for_tool(&label);
    let out = dedup::process(&mut sess, &label, &input, &cfg).unwrap_or_else(|| input.clone());
    store::log_stat(&key, &label, input.len(), out.len());
    print!("{out}");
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

fn stats(args: &[String]) -> i32 {
    let price: f64 = flag(args, "--price").and_then(|p| p.parse().ok()).unwrap_or(3.0);
    let data = std::fs::read_to_string(store::root().join("stats.tsv")).unwrap_or_default();
    let (mut calls, mut hits, mut before, mut after) = (0u64, 0u64, 0u64, 0u64);
    let mut sessions = std::collections::HashSet::new();
    for l in data.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 5 {
            continue;
        }
        let (b, a): (u64, u64) = (f[3].parse().unwrap_or(0), f[4].parse().unwrap_or(0));
        calls += 1;
        sessions.insert(f[1].to_string());
        before += b;
        after += a;
        if a < b {
            hits += 1;
        }
    }
    let saved = before.saturating_sub(after);
    let tok = saved / 4; // ~4 bytes/token; an estimate, not a tokenizer
    let pct = if before > 0 { saved as f64 * 100.0 / before as f64 } else { 0.0 };
    println!("sessions        {}", sessions.len());
    println!("tool outputs    {calls} ({hits} shrunk)");
    println!("bytes in/out    {before} -> {after}  (-{pct:.1}%)");
    println!("tokens saved    ~{tok}  (bytes/4)");
    println!("at ${price}/Mtok  ~${:.2}  per time each output is re-read: more with every turn", tok as f64 * price / 1e6);
    0
}

fn reset(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--all") {
        store::reset_all();
    } else if args.iter().any(|a| a == "--hook") {
        let v: serde_json::Value = serde_json::from_str(&stdin_string()).unwrap_or_default();
        let sid = ["session_id", "sessionId"]
            .iter()
            .find_map(|k| v.get(*k).and_then(|s| s.as_str()))
            .unwrap_or("default");
        store::reset_session(sid);
    } else {
        store::reset_session(&flag(args, "--session").unwrap_or_else(|| "default".into()));
    }
    0
}

fn bill_cmd(args: &[String]) -> i32 {
    let price_override = flag(args, "--price").and_then(|s| bill::parse_price_override(&s));
    let paths: Vec<std::path::PathBuf> = args
        .iter()
        .filter(|a| *a != "--price" && !args.iter().position(|x| x == "--price").map(|i| args.get(i + 1) == Some(a)).unwrap_or(false))
        .map(std::path::PathBuf::from)
        .collect();
    let paths = if paths.is_empty() { bill::default_transcript_paths() } else { paths };
    bill::print_bill(&paths, price_override.as_ref())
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
        "stats" => stats(rest),
        "bill" => bill_cmd(rest),
        "reset" => reset(rest),
        "init" => init::run(rest),
        "version" | "--version" | "-V" => {
            println!("piggybank {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            0
        }
        _ => {
            eprint!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}
