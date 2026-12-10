//! `piggybank bill`: read Claude Code transcripts, sum token usage, price it.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::ui;

/// Token counts from one usage record.
#[derive(Debug, Default, Clone)]
pub struct Usage {
    pub input: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl Usage {
    pub fn add(&mut self, other: &Usage) {
        self.input += other.input;
        self.cache_write_5m += other.cache_write_5m;
        self.cache_write_1h += other.cache_write_1h;
        self.cache_read += other.cache_read;
        self.output += other.output;
    }

    pub fn total_cache_write(&self) -> u64 {
        self.cache_write_5m + self.cache_write_1h
    }

    pub fn total_tokens(&self) -> u64 {
        self.input + self.total_cache_write() + self.cache_read + self.output
    }
}

/// Per-million-token prices in USD.
#[derive(Debug, Clone)]
pub struct Prices {
    pub input: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
    pub output: f64,
}

impl Prices {
    pub fn cost(&self, u: &Usage) -> f64 {
        u.input as f64 * self.input / 1e6
            + u.cache_write_5m as f64 * self.cache_write_5m / 1e6
            + u.cache_write_1h as f64 * self.cache_write_1h / 1e6
            + u.cache_read as f64 * self.cache_read / 1e6
            + u.output as f64 * self.output / 1e6
    }
}

/// A pricing table entry: model prefix and prices.
struct PriceEntry {
    prefix: &'static str,
    prices: Prices,
}

/// Build prices from base input/output rates and cache read override.
/// Cache write 5m = 1.25x input, cache write 1h = 2x input.
/// Cache read = `cache_read` (explicitly set per model).
fn make_prices(input: f64, output: f64, cache_read: f64) -> Prices {
    Prices {
        input,
        cache_write_5m: input * 1.25,
        cache_write_1h: input * 2.0,
        cache_read,
        output,
    }
}

/// Built-in pricing table. Sorted longest prefix first so that e.g.
/// "claude-opus-5-5" matches before "claude-opus-5".
///
/// Prices from the Anthropic API (Dec 2026). Cache writes are 1.25x (5m TTL)
/// or 2x (1h TTL) base input. Cache reads vary by model.
fn pricing_table() -> Vec<PriceEntry> {
    vec![
        // Fable / Mythos 5.2: $8 input, $40 output, cache read $0.20
        PriceEntry { prefix: "claude-fable-5-2",   prices: make_prices(8.0,  40.0, 0.20) },
        PriceEntry { prefix: "claude-mythos-5-2",  prices: make_prices(8.0,  40.0, 0.20) },
        // Fable / Mythos 5.1: $10 input, $50 output, cache read $0.25
        PriceEntry { prefix: "claude-fable-5-1",   prices: make_prices(10.0, 50.0, 0.25) },
        PriceEntry { prefix: "claude-mythos-5-1",  prices: make_prices(10.0, 50.0, 0.25) },
        // Fable 5: $10 input, $50 output, cache read 0.1x = $1.00
        PriceEntry { prefix: "claude-fable-5",     prices: make_prices(10.0, 50.0, 1.00) },
        // Opus 5.5: $4 input, $20 output, cache read $0.20
        PriceEntry { prefix: "claude-opus-5-5",    prices: make_prices(4.0,  20.0, 0.20) },
        // Opus 5: $5 input, $25 output, cache read 0.1x = $0.50
        PriceEntry { prefix: "claude-opus-5",      prices: make_prices(5.0,  25.0, 0.50) },
        // Opus 4.8: $5 input, $25 output, cache read 0.1x = $0.50
        PriceEntry { prefix: "claude-opus-4-8",    prices: make_prices(5.0,  25.0, 0.50) },
        // Opus 4.7: $5 input, $25 output, cache read 0.1x = $0.50
        PriceEntry { prefix: "claude-opus-4-7",    prices: make_prices(5.0,  25.0, 0.50) },
        // Opus 4.6: $5 input, $25 output, cache read 0.1x = $0.50
        PriceEntry { prefix: "claude-opus-4-6",    prices: make_prices(5.0,  25.0, 0.50) },
        // Sonnet 5.5: $2 input, $10 output, cache read $0.10
        PriceEntry { prefix: "claude-sonnet-5-5",  prices: make_prices(2.0,  10.0, 0.10) },
        // Sonnet 5: $2 input, $10 output, cache read 0.1x = $0.20
        PriceEntry { prefix: "claude-sonnet-5",    prices: make_prices(2.0,  10.0, 0.20) },
        // Sonnet 4.6: $3 input, $15 output, cache read 0.1x = $0.30
        PriceEntry { prefix: "claude-sonnet-4-6",  prices: make_prices(3.0,  15.0, 0.30) },
        // Haiku 5.5: $0.10 input, $0.50 output, cache read 0.1x = $0.01
        PriceEntry { prefix: "claude-haiku-5-5",   prices: make_prices(0.10, 0.50, 0.01) },
        // Haiku 4.5: $1 input, $5 output, cache read 0.1x = $0.10
        PriceEntry { prefix: "claude-haiku-4-5",   prices: make_prices(1.0,  5.0,  0.10) },
    ]
}

/// Match a model ID against a prefix. Matches if the model is exactly the
/// prefix, or is the prefix followed by a hyphen and a date stamp (8+ digits).
/// This prevents "claude-fable-5-20260101" from matching "claude-fable-5-2".
fn model_matches(model: &str, prefix: &str) -> bool {
    if model == prefix {
        return true;
    }
    if let Some(rest) = model.strip_prefix(prefix) {
        if let Some(after_dash) = rest.strip_prefix('-') {
            return after_dash.len() >= 8
                && after_dash.as_bytes().iter().take(8).all(|b| b.is_ascii_digit());
        }
    }
    false
}

/// Look up built-in prices for a model ID.
pub fn builtin_prices(model: &str) -> Option<Prices> {
    for entry in &pricing_table() {
        if model_matches(model, entry.prefix) {
            return Some(entry.prices.clone());
        }
    }
    None
}

/// Parsed from one transcript JSONL line.
#[derive(Debug)]
pub struct LineRecord {
    pub message_id: String,
    pub model: String,
    pub usage: Usage,
}

/// Parse a single JSONL line. Returns None for malformed or usage-less lines.
///
/// Real Claude Code transcript format:
///   {"type":"assistant","message":{"id":"msg_...","model":"claude-...","usage":{...}},...}
/// Model and usage are inside the `message` object.
pub fn parse_line(line: &str) -> Option<LineRecord> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let msg = v.get("message")?;
    let model = msg.get("model")?.as_str()?;
    let message_id = msg.get("id")?.as_str()?;
    let usage = msg.get("usage")?;
    let input = usage.get("input_tokens")?.as_u64().unwrap_or(0);

    // Cache write TTL breakdown
    let cache_creation = usage.get("cache_creation");
    let (cw5, cw1h) = if let Some(cc) = cache_creation.and_then(|c| c.as_object()) {
        (
            cc.get("ephemeral_5m_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            cc.get("ephemeral_1h_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        )
    } else {
        // Fallback: treat total cache_creation_input_tokens as 5m (the default TTL)
        let total = usage.get("cache_creation_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
        (total, 0)
    };

    Some(LineRecord {
        message_id: message_id.to_string(),
        model: model.to_string(),
        usage: Usage {
            input,
            cache_write_5m: cw5,
            cache_write_1h: cw1h,
            cache_read: usage.get("cache_read_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            output: usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        },
    })
}

/// Aggregated usage per model from a transcript.
#[derive(Debug, Default)]
pub struct ModelSummary {
    pub usage: Usage,
    pub priced: bool,
    pub cost: f64,
}

/// Summary of one conversation's transcripts.
#[derive(Debug, Default)]
pub struct Summary {
    pub models: BTreeMap<String, ModelSummary>,
    pub total_usage: Usage,
    pub total_cost: f64,
    pub has_unpriced: bool,
}

/// Summarize transcripts together. `price_override` applies to ALL models when given.
/// Each unique `message.id` is counted only once (Claude Code writes multiple
/// JSONL lines per assistant message, all with identical usage).
fn summarize(transcripts: &[String], price_override: Option<&Prices>) -> Summary {
    let mut summary = Summary::default();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for line in transcripts.iter().flat_map(|t| t.lines()) {
        let Some(rec) = parse_line(line) else { continue };
        if !seen_ids.insert(rec.message_id.clone()) {
            continue; // already counted this message
        }
        let entry = summary.models.entry(rec.model.clone()).or_default();
        entry.usage.add(&rec.usage);
        summary.total_usage.add(&rec.usage);
    }
    // Price each model
    for (model, ms) in &mut summary.models {
        if let Some(ovr) = price_override {
            ms.cost = ovr.cost(&ms.usage);
            ms.priced = true;
        } else if let Some(prices) = builtin_prices(model) {
            ms.cost = prices.cost(&ms.usage);
            ms.priced = true;
        } else {
            ms.priced = false;
            summary.has_unpriced = true;
        }
        summary.total_cost += ms.cost;
    }
    summary
}

/// Parse a --price flag value per 1M tokens.
/// Accepts 4 fields: "input,cache_write,cache_read,output" (write price for both TTLs)
/// or 5 fields: "input,cache_write_5m,cache_write_1h,cache_read,output"
pub fn parse_price_override(s: &str) -> Option<Prices> {
    let parts: Vec<f64> = s
        .split(',')
        .map(|p| p.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0))
        .collect::<Option<_>>()?;
    let (input, cache_write_5m, cache_write_1h, cache_read, output) = match parts[..] {
        [i, cw, cr, o] => (i, cw, cw, cr, o),
        [i, cw5, cw1h, cr, o] => (i, cw5, cw1h, cr, o),
        _ => return None,
    };
    Some(Prices { input, cache_write_5m, cache_write_1h, cache_read, output })
}

/// `(tool_use_id, tool name)` of each call in a transcript that succeeded, so PostToolUse
/// should have seen it. Failed and denied calls (`is_error`) and calls still without a
/// result never reach that hook.
fn completed_calls(transcripts: &[String]) -> Vec<(String, String)> {
    let mut calls = Vec::new();
    let mut succeeded = HashSet::new();
    for line in transcripts.iter().flat_map(|t| t.lines()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let kind = v["type"].as_str();
        let Some(blocks) = v["message"]["content"].as_array() else { continue };
        for b in blocks {
            match (kind, b["type"].as_str()) {
                (Some("assistant"), Some("tool_use")) => {
                    if let (Some(id), Some(name)) = (b["id"].as_str(), b["name"].as_str()) {
                        calls.push((id.to_string(), name.to_string()));
                    }
                }
                (Some("user"), Some("tool_result")) if b["is_error"] != true => {
                    if let Some(id) = b["tool_use_id"].as_str() {
                        succeeded.insert(id.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    // `remove` also lists a call once if the transcript repeats it.
    calls.retain(|(id, _)| succeeded.remove(id));
    calls
}

/// The transcripts of one conversation: the main agent's and its subagents'.
struct Conversation {
    /// `<project dir>/<session id>`: where its transcripts live.
    dir: PathBuf,
    transcripts: Vec<String>,
    subagents: usize,
}

/// The conversation a transcript belongs to, and whether it is a subagent's.
/// Subagents sit under `<project>/<session id>/subagents/`, beside `<project>/<session id>.jsonl`.
fn conversation_of(path: &Path) -> (PathBuf, bool) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if name.starts_with("agent-") {
        if let Some(subagents) = path.ancestors().find(|a| a.ends_with("subagents")) {
            return (subagents.parent().unwrap_or(subagents).to_path_buf(), true);
        }
    }
    let dir = match name.strip_suffix(".jsonl") {
        Some(stem) => path.with_file_name(stem),
        None => path.to_path_buf(),
    };
    (dir, false)
}

/// Reads every transcript before anything is printed, so a bad path never gives a partial bill.
fn read_conversations(paths: &[PathBuf]) -> Result<Vec<Conversation>, String> {
    let mut conversations: Vec<Conversation> = Vec::new();
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let (dir, subagent) = conversation_of(path);
        let i = conversations.iter().position(|c| c.dir == dir).unwrap_or_else(|| {
            conversations.push(Conversation { dir, transcripts: Vec::new(), subagents: 0 });
            conversations.len() - 1
        });
        conversations[i].transcripts.push(text);
        conversations[i].subagents += usize::from(subagent);
    }
    Ok(conversations)
}

fn row(t: &ui::Term, name: String, u: &Usage, cost: Option<f64>) -> Vec<String> {
    let cost = cost.map_or_else(|| t.paint(ui::DIM, "unpriced"), |c| t.paint(ui::GOLD, ui::dollars(c)));
    let mut r = vec![name];
    r.extend([u.input, u.total_cache_write(), u.cache_read, u.output].map(|n| t.paint(ui::CREAM, ui::count(n))));
    r.push(cost);
    r
}

fn model_rows(t: &ui::Term, models: &BTreeMap<String, ModelSummary>) -> Vec<Vec<String>> {
    models.iter().map(|(m, ms)| row(t, t.paint(ui::ACCENT, m), &ms.usage, ms.priced.then_some(ms.cost))).collect()
}

const HEAD: [&str; 6] = ["model", "input", "cache-write", "cache-read", "output", "cost"];

/// Format and print the bill output.
pub fn print_bill(paths: &[PathBuf], price_override: Option<&Prices>) -> i32 {
    if paths.is_empty() {
        ui::error("bill: no transcript files found");
        return 1;
    }
    let conversations = match read_conversations(paths) {
        Ok(c) => c,
        Err(e) => {
            ui::error(format!("bill: {e}"));
            return 1;
        }
    };

    let t = ui::out();
    let mut grand = Summary::default();
    let logged: HashSet<String> = crate::store::read_log().into_iter().map(|r| r.tool_use_id).collect();
    print!("{}", t.banner());

    for (i, c) in conversations.iter().enumerate() {
        let summary = summarize(&c.transcripts, price_override);
        let heading = conversations.len() > 1 || c.subagents > 0;
        if heading {
            if i > 0 { println!(); }
            let name = |p: Option<&Path>| {
                p.and_then(Path::file_name).map_or("?".into(), |n| n.to_string_lossy().into_owned())
            };
            println!("{}", t.bold(ui::ACCENT, format!("--- conversation {}/{}", name(c.dir.parent()), name(Some(&c.dir)))));
        }
        if c.subagents > 0 {
            let s = if c.subagents == 1 { "" } else { "s" };
            println!("{}", t.paint(ui::DIM, format!("includes {} subagent transcript{s}", c.subagents)));
        }

        if !summary.models.is_empty() {
            let footer = heading.then(|| row(t, t.bold(ui::CREAM, "total"), &summary.total_usage, Some(summary.total_cost)));
            print!("{}", t.table(&HEAD, &model_rows(t, &summary.models), footer));
        }

        let mut missed = completed_calls(&c.transcripts);
        missed.retain(|(id, _)| !logged.contains(id));
        let label = t.paint(ui::DIM, "never ran:");
        if missed.is_empty() {
            println!("{label} {}", t.paint(ui::CREAM, "none"));
        } else {
            println!("{label} {}", t.paint(ui::WARN, missed.len()));
            for (id, name) in missed {
                println!("  {} {}", t.paint(ui::CREAM, id), t.paint(ui::DIM, name));
            }
        }

        // Aggregate into grand totals
        grand.total_usage.add(&summary.total_usage);
        grand.total_cost += summary.total_cost;
        grand.has_unpriced |= summary.has_unpriced;
        for (model, ms) in summary.models {
            let entry = grand.models.entry(model).or_default();
            entry.usage.add(&ms.usage);
            entry.cost += ms.cost;
            entry.priced = ms.priced;
        }
    }

    println!();
    println!(
        "{}  {}  {}{}",
        t.bold(ui::GOLD, "TOTAL"),
        t.paint(ui::CREAM, format!("{} tokens", ui::count(grand.total_usage.total_tokens()))),
        t.bold(ui::GOLD, ui::dollars(grand.total_cost)),
        if grand.has_unpriced { t.paint(ui::WARN, "  (some models unpriced)") } else { String::new() },
    );
    let w = grand.models.keys().map(|m| m.chars().count()).max().unwrap_or(0);
    for (model, ms) in &grand.models {
        let share = if ms.priced { t.gauge(ms.cost, grand.total_cost) } else { t.paint(ui::DIM, "unpriced") };
        println!("  {}  {share}", t.paint(ui::ACCENT, format!("{model:<w$}")));
    }
    0
}

/// Every `agent-*.jsonl` under a conversation's subagents directory, at any depth
/// (workflow subagents sit in `workflows/<run>/`).
fn subagent_transcripts(dir: &Path, paths: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            subagent_transcripts(&e.path(), paths);
        } else if name.starts_with("agent-") && name.ends_with(".jsonl") {
            paths.push(e.path());
        }
    }
}

/// Discover the transcripts of the conversations in the hook log.
/// Transcripts live at ~/.claude/projects/<project>/<session_id>.jsonl
/// and subagent transcripts under <project>/<session_id>/subagents/.
pub fn default_transcript_paths() -> Vec<PathBuf> {
    // A Session key is `<session id>` or `<session id>.<agent id>`: one conversation either way.
    let sessions: HashSet<String> = crate::store::read_log()
        .iter()
        .map(|r| r.key.split('.').next().unwrap_or_default().to_string())
        .collect();

    let mut paths = Vec::new();
    if let Some(home) = crate::store::home_dir() {
        let claude_dir = home.join(".claude").join("projects");
        if let Ok(projects) = std::fs::read_dir(&claude_dir) {
            for project in projects.flatten() {
                let project_path = project.path();
                // Main agent transcripts: <project>/<session_id>.jsonl
                if let Ok(entries) = std::fs::read_dir(&project_path) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if let Some(session_id) = name.strip_suffix(".jsonl") {
                            // Keys can't be reversed once altered, so sanitize the file's id.
                            if sessions.contains(&crate::store::sanitize(session_id)) {
                                paths.push(entry.path());
                                subagent_transcripts(&project_path.join(session_id).join("subagents"), &mut paths);
                            }
                        }
                    }
                }
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summarize_transcript(path: &Path, price_override: Option<&Prices>) -> Summary {
        summarize(&[std::fs::read_to_string(path).unwrap()], price_override)
    }

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    // --- Seam 1: parse_line ---

    #[test]
    fn parse_line_extracts_usage_model_and_id() {
        let line = r#"{"type":"assistant","message":{"id":"msg_001","model":"claude-sonnet-4-6","usage":{"input_tokens":1000,"cache_creation_input_tokens":500,"cache_read_input_tokens":200,"output_tokens":100,"cache_creation":{"ephemeral_5m_input_tokens":300,"ephemeral_1h_input_tokens":200}}}}"#;
        let rec = parse_line(line).unwrap();
        assert_eq!(rec.model, "claude-sonnet-4-6");
        assert_eq!(rec.message_id, "msg_001");
        assert_eq!(rec.usage.input, 1000);
        assert_eq!(rec.usage.cache_write_5m, 300);
        assert_eq!(rec.usage.cache_write_1h, 200);
        assert_eq!(rec.usage.cache_read, 200);
        assert_eq!(rec.usage.output, 100);
    }

    #[test]
    fn parse_line_fallback_no_cache_creation_object() {
        // When cache_creation sub-object is missing, fall back to cache_creation_input_tokens as 5m
        let line = r#"{"type":"assistant","message":{"id":"msg_002","model":"claude-sonnet-4-6","usage":{"input_tokens":100,"cache_creation_input_tokens":50,"cache_read_input_tokens":10,"output_tokens":20}}}"#;
        let rec = parse_line(line).unwrap();
        assert_eq!(rec.usage.cache_write_5m, 50);
        assert_eq!(rec.usage.cache_write_1h, 0);
    }

    #[test]
    fn parse_line_returns_none_for_non_json() {
        assert!(parse_line("this is not json").is_none());
    }

    #[test]
    fn parse_line_returns_none_for_no_usage() {
        assert!(parse_line(r#"{"type":"tool_result","tool_use_id":"toolu_abc"}"#).is_none());
    }

    #[test]
    fn parse_line_returns_none_for_no_message_id() {
        let line = r#"{"type":"assistant","message":{"model":"claude-sonnet-4-6","usage":{"input_tokens":100}}}"#;
        assert!(parse_line(line).is_none());
    }

    #[test]
    fn parse_line_returns_none_for_no_model() {
        let line = r#"{"type":"assistant","message":{"id":"msg_x","usage":{"input_tokens":100}}}"#;
        assert!(parse_line(line).is_none());
    }

    // --- Seam 2: model matching ---

    #[test]
    fn model_matches_exact() {
        assert!(model_matches("claude-opus-5-5", "claude-opus-5-5"));
    }

    #[test]
    fn model_matches_with_date_suffix() {
        assert!(model_matches("claude-opus-5-5-20260101", "claude-opus-5-5"));
    }

    #[test]
    fn model_does_not_match_different_version() {
        // "claude-opus-5-5" prefix must NOT match "claude-opus-5" model
        assert!(!model_matches("claude-opus-5", "claude-opus-5-5"));
    }

    #[test]
    fn model_does_not_match_across_version_boundary() {
        // "claude-fable-5-20260101" must NOT match "claude-fable-5-2" prefix
        assert!(!model_matches("claude-fable-5-20260101", "claude-fable-5-2"));
        // But it should match "claude-fable-5"
        assert!(model_matches("claude-fable-5-20260101", "claude-fable-5"));
    }

    // --- Seam 3: pricing ---

    #[test]
    fn builtin_prices_sonnet_4_6() {
        let p = builtin_prices("claude-sonnet-4-6").unwrap();
        assert!((p.input - 3.0).abs() < 0.001);
        assert!((p.cache_write_5m - 3.75).abs() < 0.001);
        assert!((p.cache_write_1h - 6.0).abs() < 0.001);
        assert!((p.cache_read - 0.30).abs() < 0.001);
        assert!((p.output - 15.0).abs() < 0.001);
    }

    #[test]
    fn builtin_prices_opus_5_5() {
        let p = builtin_prices("claude-opus-5-5").unwrap();
        assert!((p.input - 4.0).abs() < 0.001);
        assert!((p.cache_write_5m - 5.0).abs() < 0.001);
        assert!((p.cache_write_1h - 8.0).abs() < 0.001);
        assert!((p.cache_read - 0.20).abs() < 0.001);
        assert!((p.output - 20.0).abs() < 0.001);
    }

    #[test]
    fn builtin_prices_fable_5_2() {
        let p = builtin_prices("claude-fable-5-2").unwrap();
        assert!((p.input - 8.0).abs() < 0.001);
        assert!((p.cache_read - 0.20).abs() < 0.001);
        assert!((p.output - 40.0).abs() < 0.001);
    }

    #[test]
    fn builtin_prices_haiku_5_5() {
        let p = builtin_prices("claude-haiku-5-5").unwrap();
        assert!((p.input - 0.10).abs() < 0.001);
        assert!((p.output - 0.50).abs() < 0.001);
    }

    #[test]
    fn builtin_prices_with_date_suffix() {
        let p = builtin_prices("claude-opus-4-6-20260101").unwrap();
        assert!((p.input - 5.0).abs() < 0.001);
    }

    #[test]
    fn builtin_prices_unknown_returns_none() {
        assert!(builtin_prices("claude-future-7-20270101").is_none());
    }

    #[test]
    fn builtin_prices_old_model_is_unpriced() {
        // Old models like claude-sonnet-4-20250514 (Sonnet 4, not 4.6) must NOT
        // match claude-sonnet-4-6 pricing. They are unpriced.
        assert!(builtin_prices("claude-sonnet-4-20250514").is_none());
        assert!(builtin_prices("claude-opus-4-20250514").is_none());
        assert!(builtin_prices("claude-haiku-3-5-20241022").is_none());
    }

    #[test]
    fn newer_model_does_not_get_older_price() {
        // A hypothetical claude-sonnet-6 must not match claude-sonnet-5-5
        assert!(builtin_prices("claude-sonnet-6").is_none());
        // claude-opus-6 must not match any existing prefix
        assert!(builtin_prices("claude-opus-6").is_none());
    }

    #[test]
    fn price_override_applies_to_all() {
        let ovr = Prices { input: 10.0, cache_write_5m: 10.0, cache_write_1h: 10.0, cache_read: 10.0, output: 10.0 };
        let u = Usage { input: 1_000_000, cache_write_5m: 0, cache_write_1h: 0, cache_read: 0, output: 0 };
        assert!((ovr.cost(&u) - 10.0).abs() < 0.001);
    }

    #[test]
    fn cost_accounts_for_cache_write_ttl() {
        let p = builtin_prices("claude-sonnet-4-6").unwrap();
        let u = Usage { input: 0, cache_write_5m: 1_000_000, cache_write_1h: 1_000_000, cache_read: 0, output: 0 };
        // 1M * 3.75 + 1M * 6.0 = $9.75
        let cost = p.cost(&u);
        assert!((cost - 9.75).abs() < 0.001, "got {cost}");
    }

    // --- Seam 4: summarize ---

    #[test]
    fn summarize_known_model_fixture() {
        // known_model.jsonl has msg_001 (duplicated on 2 lines) and msg_002 (1 line)
        // msg_001: 1000 input, 300 cw5m + 200 cw1h, 200 cache_read, 100 output
        // msg_002: 2000 input, 0 cw5m + 0 cw1h, 800 cache_read, 300 output
        // Total: 3000 input, 300 cw5m + 200 cw1h, 1000 cache_read, 400 output
        let s = summarize_transcript(&fixture("known_model.jsonl"), None);
        let u = &s.total_usage;
        assert_eq!(u.input, 3000);
        assert_eq!(u.cache_write_5m, 300);
        assert_eq!(u.cache_write_1h, 200);
        assert_eq!(u.cache_read, 1000);
        assert_eq!(u.output, 400);
        assert!(!s.has_unpriced);
        // Cost: 3000*3/1e6 + 300*3.75/1e6 + 200*6.0/1e6 + 1000*0.30/1e6 + 400*15/1e6
        //      = 0.009 + 0.001125 + 0.0012 + 0.0003 + 0.006 = 0.017625
        assert!((s.total_cost - 0.017625).abs() < 0.000001, "got {}", s.total_cost);
    }

    #[test]
    fn summarize_deduplicates_by_message_id() {
        // known_model.jsonl has msg_001 on 2 lines (duplicate). Without dedup,
        // input would be 4000 (1000+1000+2000); with dedup, 3000 (1000+2000).
        let s = summarize_transcript(&fixture("known_model.jsonl"), None);
        assert_eq!(s.total_usage.input, 3000, "must count each message.id once");
    }

    #[test]
    fn summarize_unknown_model_is_unpriced() {
        let s = summarize_transcript(&fixture("unknown_model.jsonl"), None);
        assert!(s.has_unpriced);
        assert_eq!(s.total_usage.input, 500);
        assert!((s.total_cost - 0.0).abs() < 0.000001);
    }

    #[test]
    fn summarize_malformed_skips_bad_lines() {
        // malformed.jsonl has 4 lines: garbage, one valid sonnet line, incomplete json, empty message
        // Valid line (msg_020): 1000 input, 0 cache-write, 0 cache-read, 200 output
        let s = summarize_transcript(&fixture("malformed.jsonl"), None);
        assert_eq!(s.total_usage.input, 1000);
        assert_eq!(s.total_usage.output, 200);
    }

    #[test]
    fn price_override_changes_dollars_not_tokens() {
        let ovr = Prices { input: 10.0, cache_write_5m: 10.0, cache_write_1h: 10.0, cache_read: 10.0, output: 10.0 };
        let s_default = summarize_transcript(&fixture("known_model.jsonl"), None);
        let s_override = summarize_transcript(&fixture("known_model.jsonl"), Some(&ovr));
        // Tokens identical
        assert_eq!(s_default.total_usage.input, s_override.total_usage.input);
        assert_eq!(s_default.total_usage.output, s_override.total_usage.output);
        // Cost differs
        // With override: (3000+300+200+1000+400) * 10 / 1e6 = 4900 * 10 / 1e6 = 0.049
        assert!((s_override.total_cost - 0.049).abs() < 0.000001, "got {}", s_override.total_cost);
        assert!((s_default.total_cost - s_override.total_cost).abs() > 0.001);
    }

    // --- parse_price_override ---

    #[test]
    fn parse_price_override_4_fields() {
        let p = parse_price_override("3,3.75,0.30,15").unwrap();
        assert!((p.input - 3.0).abs() < 0.001);
        assert!((p.cache_write_5m - 3.75).abs() < 0.001);
        assert!((p.cache_write_1h - 3.75).abs() < 0.001); // same for both TTLs
        assert!((p.output - 15.0).abs() < 0.001);
    }

    #[test]
    fn parse_price_override_5_fields() {
        let p = parse_price_override("3,3.75,6.0,0.30,15").unwrap();
        assert!((p.cache_write_5m - 3.75).abs() < 0.001);
        assert!((p.cache_write_1h - 6.0).abs() < 0.001);
        assert!((p.cache_read - 0.30).abs() < 0.001);
    }

    #[test]
    fn parse_price_override_wrong_count() {
        assert!(parse_price_override("3,4").is_none());
        assert!(parse_price_override("1,2,3,4,5,6").is_none());
    }
}
