//! The token-saving core. Lossless by design: everything elided is kept on disk and
//! retrievable with `piggybank show <id>`. No per-command summarizers, no guessing.
//!
//! Pipeline for one tool output:
//!   1. strip ANSI escapes and carriage-return progress bars
//!   2. collapse runs of identical consecutive lines
//!   3. whole-output dedup: identical to an earlier output this session -> one-line marker
//!   4. run dedup: >= N consecutive lines all piggybank earlier this session -> one-line marker

use crate::store::{fnv, get_blob, id, put_blob, Session};

pub struct Config {
    pub min_bytes: usize,
    pub run: usize,
    pub is_read: bool,
}

fn env_usize(k: &str, d: usize) -> usize {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

impl Config {
    pub fn for_tool(tool: &str) -> Self {
        let t = tool.to_ascii_lowercase();
        // Read tools are never cleaned or partly elided; only whole-output dedup applies.
        let is_read = t == "read" || t == "view" || t.ends_with("read_file");
        Config {
            min_bytes: env_usize("PIGGY_MIN_BYTES", 256),
            run: env_usize("PIGGY_RUN", 8).max(2),
            is_read,
        }
    }
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            match it.peek() {
                Some('[') => {
                    it.next();
                    // CSI: params then a final byte in @..~
                    for d in it.by_ref() {
                        if ('@'..='~').contains(&d) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    // OSC: until BEL or ESC \
                    while let Some(d) = it.next() {
                        if d == '\x07' {
                            break;
                        }
                        if d == '\x1b' && it.peek() == Some(&'\\') {
                            it.next();
                            break;
                        }
                    }
                }
                _ => {
                    it.next();
                }
            }
        } else {
            out.push(c);
        }
    }
    // Progress bars redraw with bare \r: keep only the final state of each line.
    if out.contains('\r') {
        out = out
            .split('\n')
            .map(|l| {
                let l = l.strip_suffix('\r').unwrap_or(l);
                l.rsplit('\r').next().unwrap_or(l)
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    out
}

pub fn collapse_repeats(s: &str, orig_id: &str) -> String {
    let lines: Vec<&str> = s.split('\n').map(|l| l.trim_end()).collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j] == lines[i] {
            j += 1;
        }
        let n = j - i;
        if n >= 3 && !lines[i].is_empty() {
            out.push(lines[i].to_string());
            out.push(format!(
                "[oink#{0}: line above repeated {1} more times. Full text: `piggybank show {0}`]",
                orig_id,
                n - 1
            ));
        } else {
            out.extend(lines[i..j].iter().map(|l| l.to_string()));
        }
        i = j;
    }
    out.join("\n")
}

fn line_key(l: &str) -> Option<u64> {
    let t = l.trim();
    if t.len() < 8 {
        None // braces, blank lines: neutral, never count toward a run
    } else {
        Some(fnv(t.as_bytes()))
    }
}

fn elide_runs(sess: &Session, text: &str, run: usize, orig_id: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let n = lines.len();
    let mut out: Vec<String> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let mut j = i;
        let mut substantive = 0;
        while j < n {
            match line_key(lines[j]) {
                None => j += 1,
                Some(k) if sess.lines.contains(&k) => {
                    substantive += 1;
                    j += 1
                }
                _ => break,
            }
        }
        if substantive >= run {
            out.push(format!(
                "[oink#{0}: {1} lines identical to earlier output, already in context. Full text: `piggybank show {0}`]",
                orig_id,
                j - i
            ));
            i = j;
        } else {
            out.extend(lines[i..j].iter().map(|l| l.to_string()));
            if j < n {
                out.push(lines[j].to_string());
            }
            i = j + 1;
        }
    }
    out.join("\n")
}

/// Verify on hit: the hash only proposes a candidate, the stored bytes decide.
fn verified(stored: Option<&str>, candidate: &str) -> bool {
    stored == Some(candidate)
}

/// Returns Some(new_text) when the output should be replaced, None to leave it alone.
pub fn process(sess: &mut Session, label: &str, input: &str, cfg: &Config) -> Option<String> {
    // Sub-threshold outputs are left untouched: a marker would cost more than it saves,
    // and cleaning without storing the Original would violate ADR-0001.
    if input.len() < cfg.min_bytes {
        return None;
    }

    // Hash and store the Original before any cleanup (ADR-0001: Lossless means Original bytes).
    let h = fnv(input.as_bytes());

    let clean = if cfg.is_read {
        // Read tools: never cleaned, pass through as-is.
        input.to_string()
    } else {
        // Non-Read tools: cleanup still shortens what the model sees.
        collapse_repeats(&strip_ansi(input), &id(h))
    };

    // Store the Original for `piggybank show`. A hit must compare against what was
    // stored earlier, so only a first sight writes.
    if !sess.full.contains_key(&h) {
        put_blob(h, input);
    }
    // Every Marker below points at this id: on a mismatch, emit none of them.
    if !verified(get_blob(&id(h)).as_deref(), input) {
        sess.touch();
        return None;
    }

    // Whole-output dedup matches on Original hash.
    if let Some(e) = sess.full.get(&h) {
        sess.touch();
        let m = format!(
            "[oink#{0}: identical to earlier output of {1}, already in context. Full text: `piggybank show {0}`]",
            id(h),
            e.label
        );
        return Some(m);
    }

    sess.record_full(h, label);

    let out = if cfg.is_read {
        clean.clone()
    } else {
        elide_runs(sess, &clean, cfg.run, &id(h))
    };

    let keys: Vec<u64> = clean.split('\n').filter_map(line_key).collect();
    sess.record_lines(&keys);
    (out != input).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_and_progress() {
        assert_eq!(strip_ansi("\x1b[32mok\x1b[0m"), "ok");
        assert_eq!(strip_ansi("10%\r50%\r100%\ndone"), "100%\ndone");
        assert_eq!(strip_ansi("\x1b]0;title\x07x"), "x");
    }

    #[test]
    fn verify_needs_identical_stored_bytes() {
        assert!(verified(Some("same\n"), "same\n"));
        assert!(!verified(Some("same"), "same\n"));
        assert!(!verified(None, "same\n"), "nothing stored, nothing to point at");
    }

    #[test]
    fn repeats() {
        let s = "a\nwarn x\nwarn x\nwarn x\nwarn x\nb";
        let out = collapse_repeats(s, "abc123");
        assert!(out.contains("[oink#abc123: line above repeated 3 more times"), "{out}");
        assert!(out.starts_with("a\nwarn x\n[oink#"), "{out}");
        assert_eq!(collapse_repeats("x\nx\ny", "abc123"), "x\nx\ny");
    }

    /// PIGGY_HOME is process-wide, so tests that use it hold this lock while they run.
    fn test_home() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!(
            "piggy-unit-{}-{}",
            std::thread::current().name().unwrap_or("t"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::env::set_var("PIGGY_HOME", &d);
        guard
    }

    #[test]
    fn show_returns_original_with_ansi_and_redraws() {
        let _h = test_home();
        let mut sess = Session::open("unit").unwrap();
        // Original has ANSI codes and \r redraws
        let original = "\x1b[32mok line 1\x1b[0m\n10%\r50%\r100%\ndone\n".to_string()
            + &(0..60).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let cfg = Config { min_bytes: 16, run: 8, is_read: false };
        let result = process(&mut sess, "Bash `cargo test`", &original, &cfg);
        // First sight: cleanup happens, so result differs from original
        assert!(result.is_some(), "cleanup should change the output");
        // But show (get_blob) must return the Original byte for byte
        let h = crate::store::fnv(original.as_bytes());
        let stored = crate::store::get_blob(&crate::store::id(h));
        assert_eq!(stored.as_deref(), Some(original.as_str()), "show must return Original bytes");
    }

    #[test]
    fn read_output_unchanged_first_sight_marker_on_repeat() {
        let _h = test_home();
        let mut sess = Session::open("unit-read").unwrap();
        // Read output with ANSI, trailing spaces and repeated lines
        let original = "\x1b[31mline1\x1b[0m\nline2   \nline2   \nline2   \nline3";
        let cfg = Config { min_bytes: 16, run: 8, is_read: true };
        // First sight: passes through unchanged
        let first = process(&mut sess, "Read `foo.rs`", original, &cfg);
        assert_eq!(first, None, "Read output must pass through unchanged on first sight");
        // Second sight: becomes whole-output Marker
        let second = process(&mut sess, "Read `foo.rs`", original, &cfg);
        assert!(second.is_some(), "Read output must become a Marker on repeat");
        let marker = second.unwrap();
        assert!(marker.starts_with("[oink#"), "must be a Marker: {marker}");
        assert!(marker.contains("Read `foo.rs`"), "Marker must name the original tool");
        // show resolves to Original
        let h = crate::store::fnv(original.as_bytes());
        let stored = crate::store::get_blob(&crate::store::id(h));
        assert_eq!(stored.as_deref(), Some(original), "show must return Original bytes including ANSI");
    }

    #[test]
    fn cleanup_marker_id_resolves_to_original() {
        let _h = test_home();
        let mut sess = Session::open("unit-cleanup").unwrap();
        // First output builds the line set
        let first_input = (0..20).map(|i| format!("test case_{i:03} ... ok")).collect::<Vec<_>>().join("\n");
        let cfg = Config { min_bytes: 16, run: 8, is_read: false };
        process(&mut sess, "Bash `cargo test`", &first_input, &cfg);
        // Second output has ANSI and shares many lines with the first -> Run marker
        let ansi_prefix = "\x1b[32mCompiling\x1b[0m foo v0.1.0\n";
        let second_input = format!("{ansi_prefix}{first_input}\ntest result: ok.");
        let result = process(&mut sess, "Bash `cargo test`", &second_input, &cfg);
        assert!(result.is_some(), "run dedup should fire");
        let out = result.unwrap();
        // The Run marker should contain an oink# id
        assert!(out.contains("[oink#"), "cleanup marker must carry an id: {out}");
        // Extract the id from the marker
        let id_start = out.find("[oink#").unwrap() + 6;
        let id_end = out[id_start..].find(':').unwrap() + id_start;
        let marker_id = &out[id_start..id_end];
        // show must resolve that id to the ORIGINAL block (with ANSI), not cleaned
        let stored = crate::store::get_blob(marker_id);
        assert!(stored.is_some(), "show must resolve the cleanup marker id");
        // The Run marker's blob is the block of elided lines, but
        // the whole-output blob should be the Original of second_input
        let h = crate::store::fnv(second_input.as_bytes());
        let whole_stored = crate::store::get_blob(&crate::store::id(h));
        assert_eq!(whole_stored.as_deref(), Some(second_input.as_str()),
            "whole-output blob must be the Original with ANSI");
    }

    #[test]
    fn run_marker_id_resolves_to_whole_original() {
        let _h = test_home();
        let mut sess = Session::open("unit-run-orig").unwrap();
        let first_input = (0..20).map(|i| format!("test case_{i:03} ... ok")).collect::<Vec<_>>().join("\n");
        let cfg = Config { min_bytes: 16, run: 8, is_read: false };
        process(&mut sess, "Bash `cargo test`", &first_input, &cfg);
        // Second output includes ANSI and shares many lines
        let ansi_line = "\x1b[32mCompiling\x1b[0m foo v0.1.0";
        let second_input = format!("{ansi_line}\n{first_input}\ntest result: ok.");
        let result = process(&mut sess, "Bash `cargo test`", &second_input, &cfg).unwrap();
        // Extract the id from the Run marker
        let id_start = result.find("[oink#").unwrap() + 6;
        let id_end = result[id_start..].find(':').unwrap() + id_start;
        let marker_id = &result[id_start..id_end];
        // The Run marker's id must resolve to the WHOLE Original of this tool call
        let stored = crate::store::get_blob(marker_id).unwrap();
        assert_eq!(stored, second_input,
            "Run marker's id must resolve to the whole Original, not just the elided block");
    }
}
