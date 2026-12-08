//! The token-saving core. Lossless by design: everything elided is kept on disk and
//! retrievable with `piggybank show <id>`. No per-command summarizers, no guessing.
//!
//! Pipeline for one tool output:
//!   1. strip ANSI escapes and carriage-return progress bars
//!   2. collapse runs of identical consecutive lines
//!   3. whole-output dedup: identical to an earlier output this session -> one-line marker
//!   4. run dedup: >= N consecutive lines all piggybank earlier this session -> one-line marker

use crate::store::{fnv, id, put_blob, Session};

pub struct Config {
    pub min_bytes: usize,
    pub run: usize,
    pub partial: bool,
}

fn env_usize(k: &str, d: usize) -> usize {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

impl Config {
    pub fn for_tool(tool: &str) -> Self {
        let t = tool.to_ascii_lowercase();
        // File reads feed exact-match edits; only elide partial runs there if opted in.
        let is_read = t == "read" || t == "view" || t.ends_with("read_file");
        let partial_read = std::env::var("PIGGY_PARTIAL_READ").map(|v| v == "1").unwrap_or(false);
        Config {
            min_bytes: env_usize("PIGGY_MIN_BYTES", 256),
            run: env_usize("PIGGY_RUN", 8).max(2),
            partial: !is_read || partial_read,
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

pub fn collapse_repeats(s: &str) -> String {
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
            out.push(format!("[oink: line above repeated {} more times]", n - 1));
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

fn elide_runs(sess: &Session, text: &str, run: usize) -> String {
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
            let block = lines[i..j].join("\n");
            let bh = fnv(block.as_bytes());
            put_blob(bh, &block);
            out.push(format!(
                "[oink#{0}: {1} lines identical to earlier output, already in context. Full text: `piggybank show {0}`]",
                id(bh),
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

/// Returns Some(new_text) when the output should be replaced, None to leave it alone.
pub fn process(sess: &mut Session, label: &str, input: &str, cfg: &Config) -> Option<String> {
    let clean = collapse_repeats(&strip_ansi(input));
    if clean.len() < cfg.min_bytes {
        return (clean != input).then_some(clean);
    }
    let h = fnv(clean.as_bytes());
    if let Some(e) = sess.full.get(&h) {
        sess.touch();
        put_blob(h, &clean);
        let m = format!(
            "[oink#{0}: identical to earlier output of {1}, already in context. Full text: `piggybank show {0}`]",
            id(h),
            e.label
        );
        return Some(m);
    }
    let out = if cfg.partial {
        elide_runs(sess, &clean, cfg.run)
    } else {
        clean.clone()
    };
    put_blob(h, &clean);
    sess.record_full(h, label);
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
    fn repeats() {
        let s = "a\nwarn x\nwarn x\nwarn x\nwarn x\nb";
        assert_eq!(
            collapse_repeats(s),
            "a\nwarn x\n[oink: line above repeated 3 more times]\nb"
        );
        assert_eq!(collapse_repeats("x\nx\ny"), "x\nx\ny");
    }
}
