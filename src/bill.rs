//! `piggybank bill`: read Claude Code transcripts, sum token usage, price it.

use std::collections::HashMap;
use std::path::Path;

/// Token counts from one usage record.
#[derive(Debug, Default, Clone)]
pub struct Usage {
    pub input: u64,
    pub cache_creation: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl Usage {
    pub fn add(&mut self, other: &Usage) {
        self.input += other.input;
        self.cache_creation += other.cache_creation;
        self.cache_read += other.cache_read;
        self.output += other.output;
    }

    pub fn total_tokens(&self) -> u64 {
        self.input + self.cache_creation + self.cache_read + self.output
    }
}

/// Per-million-token prices in USD.
#[derive(Debug, Clone)]
pub struct Prices {
    pub input: f64,
    pub cache_creation: f64,
    pub cache_read: f64,
    pub output: f64,
}

impl Prices {
    pub fn cost(&self, u: &Usage) -> f64 {
        u.input as f64 * self.input / 1e6
            + u.cache_creation as f64 * self.cache_creation / 1e6
            + u.cache_read as f64 * self.cache_read / 1e6
            + u.output as f64 * self.output / 1e6
    }
}

/// Built-in pricing table. Model name prefixes are matched: "claude-sonnet-4-*" etc.
fn builtin_prices(model: &str) -> Option<Prices> {
    if model.starts_with("claude-sonnet-4") {
        Some(Prices { input: 3.0, cache_creation: 3.75, cache_read: 0.30, output: 15.0 })
    } else if model.starts_with("claude-opus-4") {
        Some(Prices { input: 15.0, cache_creation: 18.75, cache_read: 1.50, output: 75.0 })
    } else if model.starts_with("claude-haiku-3.5") || model.starts_with("claude-3-5-haiku") {
        Some(Prices { input: 0.80, cache_creation: 1.0, cache_read: 0.08, output: 4.0 })
    } else {
        None
    }
}

/// Parsed from one transcript JSONL line.
#[derive(Debug)]
pub struct LineRecord {
    pub model: String,
    pub usage: Usage,
}

/// Parse a single JSONL line. Returns None for malformed or usage-less lines.
pub fn parse_line(line: &str) -> Option<LineRecord> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let model = v.get("model")?.as_str()?;
    let usage = v.get("message")?.get("usage")?;
    Some(LineRecord {
        model: model.to_string(),
        usage: Usage {
            input: usage.get("input_tokens")?.as_u64().unwrap_or(0),
            cache_creation: usage.get("cache_creation_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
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

/// Summary of one transcript file.
#[derive(Debug, Default)]
pub struct TranscriptSummary {
    pub models: HashMap<String, ModelSummary>,
    pub total_usage: Usage,
    pub total_cost: f64,
    pub has_unpriced: bool,
}

/// Summarize a transcript file. `price_override` applies to ALL models when given.
pub fn summarize_transcript(path: &Path, price_override: Option<&Prices>) -> TranscriptSummary {
    let mut summary = TranscriptSummary::default();
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return summary,
    };
    for line in content.lines() {
        let Some(rec) = parse_line(line) else { continue };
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

/// Parse a --price flag value: "input,cache_write,cache_read,output" per 1M tokens.
pub fn parse_price_override(s: &str) -> Option<Prices> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 4 { return None; }
    Some(Prices {
        input: parts[0].parse().ok()?,
        cache_creation: parts[1].parse().ok()?,
        cache_read: parts[2].parse().ok()?,
        output: parts[3].parse().ok()?,
    })
}

/// Format and print the bill output.
pub fn print_bill(paths: &[std::path::PathBuf], price_override: Option<&Prices>) -> i32 {
    if paths.is_empty() {
        eprintln!("piggybank bill: no transcript files found");
        return 1;
    }

    let mut grand_usage = Usage::default();
    let mut grand_cost = 0.0;
    let mut grand_unpriced = false;
    let mut grand_models: HashMap<String, ModelSummary> = HashMap::new();

    for (i, path) in paths.iter().enumerate() {
        let summary = summarize_transcript(path, price_override);
        let label = path.file_name().and_then(|n| n.to_str()).unwrap_or("transcript");
        let parent = path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("?");

        if paths.len() > 1 {
            if i > 0 { println!(); }
            println!("--- session {parent}/{label}");
        }

        for (model, ms) in &summary.models {
            println!(
                "  {model}: {} input, {} cache-write, {} cache-read, {} output",
                ms.usage.input, ms.usage.cache_creation, ms.usage.cache_read, ms.usage.output,
            );
            if ms.priced {
                println!("    ${:.4}", ms.cost);
            } else {
                println!("    (unpriced)");
            }
        }

        if paths.len() > 1 && !summary.models.is_empty() {
            let u = &summary.total_usage;
            println!(
                "  total: {} input, {} cache-write, {} cache-read, {} output = ${:.4}",
                u.input, u.cache_creation, u.cache_read, u.output, summary.total_cost,
            );
        }

        // Aggregate into grand totals
        grand_usage.add(&summary.total_usage);
        grand_cost += summary.total_cost;
        if summary.has_unpriced { grand_unpriced = true; }
        for (model, ms) in summary.models {
            let entry = grand_models.entry(model).or_default();
            entry.usage.add(&ms.usage);
            entry.cost += ms.cost;
            if !ms.priced { entry.priced = false; } else { entry.priced = true; }
        }
    }

    // Grand total
    if paths.len() > 1 {
        println!();
    }
    println!("TOTAL");
    for (model, ms) in &grand_models {
        println!(
            "  {model}: {} input, {} cache-write, {} cache-read, {} output",
            ms.usage.input, ms.usage.cache_creation, ms.usage.cache_read, ms.usage.output,
        );
        if ms.priced {
            println!("    ${:.4}", ms.cost);
        } else {
            println!("    (unpriced)");
        }
    }
    let u = &grand_usage;
    println!(
        "  total: {} tokens, ${:.4}{}",
        u.total_tokens(),
        grand_cost,
        if grand_unpriced { " (some models unpriced)" } else { "" },
    );
    0
}

/// Discover transcript paths from stats.tsv sessions.
pub fn default_transcript_paths() -> Vec<std::path::PathBuf> {
    let stats_path = crate::store::root().join("stats.tsv");
    let data = std::fs::read_to_string(stats_path).unwrap_or_default();
    let mut sessions = std::collections::HashSet::new();
    for line in data.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() >= 2 {
            sessions.insert(fields[1].to_string());
        }
    }

    let mut paths = Vec::new();
    if let Some(home) = crate::store::home_dir() {
        let claude_dir = home.join(".claude").join("projects");
        if let Ok(projects) = std::fs::read_dir(&claude_dir) {
            for project in projects.flatten() {
                let sessions_dir = project.path().join("sessions");
                if let Ok(session_dirs) = std::fs::read_dir(&sessions_dir) {
                    for sess_dir in session_dirs.flatten() {
                        let name = sess_dir.file_name().to_string_lossy().to_string();
                        if sessions.contains(&name) {
                            let transcript = sess_dir.path().join("transcript.jsonl");
                            if transcript.exists() {
                                paths.push(transcript);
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
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    // --- Seam 1: parse_line ---

    #[test]
    fn parse_line_extracts_usage_and_model() {
        let line = r#"{"type":"assistant","message":{"usage":{"input_tokens":1000,"cache_creation_input_tokens":500,"cache_read_input_tokens":200,"output_tokens":100}},"model":"claude-sonnet-4-20250514"}"#;
        let rec = parse_line(line).unwrap();
        assert_eq!(rec.model, "claude-sonnet-4-20250514");
        assert_eq!(rec.usage.input, 1000);
        assert_eq!(rec.usage.cache_creation, 500);
        assert_eq!(rec.usage.cache_read, 200);
        assert_eq!(rec.usage.output, 100);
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
    fn parse_line_returns_none_for_no_model() {
        let line = r#"{"type":"assistant","message":{"usage":{"input_tokens":100}}}"#;
        assert!(parse_line(line).is_none());
    }

    // --- Seam 2: pricing ---

    #[test]
    fn builtin_prices_sonnet() {
        let p = builtin_prices("claude-sonnet-4-20250514").unwrap();
        let u = Usage { input: 1_000_000, cache_creation: 1_000_000, cache_read: 1_000_000, output: 1_000_000 };
        let cost = p.cost(&u);
        // $3 + $3.75 + $0.30 + $15 = $22.05
        assert!((cost - 22.05).abs() < 0.001, "got {cost}");
    }

    #[test]
    fn builtin_prices_opus() {
        let p = builtin_prices("claude-opus-4-20250514").unwrap();
        let u = Usage { input: 1_000_000, cache_creation: 1_000_000, cache_read: 1_000_000, output: 1_000_000 };
        let cost = p.cost(&u);
        // $15 + $18.75 + $1.50 + $75 = $110.25
        assert!((cost - 110.25).abs() < 0.001, "got {cost}");
    }

    #[test]
    fn builtin_prices_haiku() {
        let p = builtin_prices("claude-haiku-3.5-20241022").unwrap();
        let u = Usage { input: 1_000_000, cache_creation: 1_000_000, cache_read: 1_000_000, output: 1_000_000 };
        let cost = p.cost(&u);
        // $0.80 + $1.00 + $0.08 + $4.00 = $5.88
        assert!((cost - 5.88).abs() < 0.001, "got {cost}");
    }

    #[test]
    fn builtin_prices_unknown_returns_none() {
        assert!(builtin_prices("claude-future-5-20270101").is_none());
    }

    #[test]
    fn price_override_applies_to_all() {
        let ovr = Prices { input: 10.0, cache_creation: 10.0, cache_read: 10.0, output: 10.0 };
        let u = Usage { input: 1_000_000, cache_creation: 0, cache_read: 0, output: 0 };
        assert!((ovr.cost(&u) - 10.0).abs() < 0.001);
    }

    // --- Seam 3: summarize_transcript ---

    #[test]
    fn summarize_known_model_fixture() {
        // known_model.jsonl has 2 assistant lines, both claude-sonnet-4-20250514
        // Line 1: 1000 input, 500 cache_creation, 200 cache_read, 100 output
        // Line 2: 2000 input, 0 cache_creation, 800 cache_read, 300 output
        // Total: 3000 input, 500 cache_creation, 1000 cache_read, 400 output
        let s = summarize_transcript(&fixture("known_model.jsonl"), None);
        let u = &s.total_usage;
        assert_eq!(u.input, 3000);
        assert_eq!(u.cache_creation, 500);
        assert_eq!(u.cache_read, 1000);
        assert_eq!(u.output, 400);
        assert!(!s.has_unpriced);
        // Cost: 3000*3/1e6 + 500*3.75/1e6 + 1000*0.30/1e6 + 400*15/1e6
        //      = 0.009 + 0.001875 + 0.0003 + 0.006 = 0.017175
        assert!((s.total_cost - 0.017175).abs() < 0.000001, "got {}", s.total_cost);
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
        // malformed.jsonl has 4 lines: garbage, one valid sonnet line, incomplete json, empty usage
        // Valid line: 1000 input, 0 cache_creation, 0 cache_read, 200 output
        let s = summarize_transcript(&fixture("malformed.jsonl"), None);
        assert_eq!(s.total_usage.input, 1000);
        assert_eq!(s.total_usage.output, 200);
    }

    #[test]
    fn price_override_changes_dollars_not_tokens() {
        let ovr = Prices { input: 10.0, cache_creation: 10.0, cache_read: 10.0, output: 10.0 };
        let s_default = summarize_transcript(&fixture("known_model.jsonl"), None);
        let s_override = summarize_transcript(&fixture("known_model.jsonl"), Some(&ovr));
        // Tokens identical
        assert_eq!(s_default.total_usage.input, s_override.total_usage.input);
        assert_eq!(s_default.total_usage.output, s_override.total_usage.output);
        // Cost differs
        // With override: (3000+500+1000+400) * 10 / 1e6 = 4900 * 10 / 1e6 = 0.049
        assert!((s_override.total_cost - 0.049).abs() < 0.000001, "got {}", s_override.total_cost);
        assert!((s_default.total_cost - s_override.total_cost).abs() > 0.001);
    }

    // --- parse_price_override ---

    #[test]
    fn parse_price_override_valid() {
        let p = parse_price_override("3,3.75,0.30,15").unwrap();
        assert!((p.input - 3.0).abs() < 0.001);
        assert!((p.output - 15.0).abs() < 0.001);
    }

    #[test]
    fn parse_price_override_wrong_count() {
        assert!(parse_price_override("3,4").is_none());
    }
}
