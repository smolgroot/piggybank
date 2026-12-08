//! The token-saving core. Lossless by design: everything elided is kept on disk and
//! retrievable with `piggybank show <id>`. No per-command summarizers, no guessing.
//!
//! Pipeline for one tool output:
//!   1. whole-output dedup: identical to an earlier output this session -> one-line marker
//!   2. run dedup: a block of >= N substantive lines found contiguously and in order in one
//!      earlier Original this session, and shown verbatim there -> one-line marker
//!   3. in the lines that stay: strip ANSI escapes and carriage-return progress bars,
//!      then collapse runs of identical consecutive lines

use crate::store::{fnv, get_blob, id, put_blob, Session, Source, HIDDEN};
use std::borrow::Cow;
use std::collections::HashMap;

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

pub fn strip_ansi(s: &str) -> Cow<'_, str> {
    // Most output has nothing to strip: don't copy it.
    if !s.bytes().any(|b| b == b'\x1b' || b == b'\r') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            match it.peek() {
                Some('[') => {
                    it.next();
                    // CSI: params then a final byte in @..~
                    // A sequence never runs past its line, so cleanup never swallows one.
                    while let Some(d) = it.next_if(|d| *d != '\n') {
                        if ('@'..='~').contains(&d) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    // OSC: until BEL or ESC \
                    while let Some(d) = it.next_if(|d| *d != '\n') {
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
                    it.next_if(|d| *d != '\n');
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
    Cow::Owned(out)
}

/// Clears `seen` for each line it drops.
pub fn collapse_repeats(s: &str, orig_id: &str, seen: &mut [bool]) -> String {
    let lines: Vec<&str> = s.split('\n').map(|l| l.trim_end()).collect();
    let mut out: Vec<Cow<str>> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j] == lines[i] {
            j += 1;
        }
        let n = j - i;
        if n >= 3 && !lines[i].is_empty() {
            out.push(lines[i].into());
            out.push(format!(
                "[oink#{0}: line above repeated {1} more times. Full text: `piggybank show {0}`]",
                orig_id,
                n - 1
            ).into());
            seen[i + 1..j].fill(false);
        } else {
            out.extend(lines[i..j].iter().map(|l| Cow::Borrowed(*l)));
        }
        i = j;
    }
    out.join("\n")
}

/// Braces and blank lines are neutral: they may sit inside a Run but never count toward it.
fn substantive(l: &str) -> bool {
    strip_ansi(l).trim().len() >= 8
}

fn line_hashes(lines: &[&str]) -> Vec<u64> {
    lines.iter().map(|l| fnv(l.as_bytes())).collect()
}

/// Bounds the work when one line occurs very often in earlier output.
const MAX_CANDIDATES: usize = 64;

struct Run {
    /// Number of lines, neutral ones included.
    len: usize,
    /// Which indexed Original it appears in, and at which line.
    src: usize,
    start: usize,
}

/// The ordered index of earlier Originals, rebuilt each call. Only lines the current
/// output also has are indexed: a Run can start nowhere else. Hashes only propose where a Run might be.
struct RunIndex<'a> {
    sources: &'a [Source],
    /// Line hash -> (source, line) of each occurrence.
    positions: HashMap<u64, Vec<(usize, usize)>>,
}

impl<'a> RunIndex<'a> {
    fn new(sources: &'a [Source], current: &[u64]) -> Self {
        let mut positions: HashMap<u64, Vec<(usize, usize)>> =
            current.iter().map(|h| (*h, Vec::new())).collect();
        for (src, source) in sources.iter().enumerate() {
            for (pos, h) in source.lines.iter().enumerate() {
                let Some(v) = positions.get_mut(h) else { continue };
                if v.len() < MAX_CANDIDATES {
                    v.push((src, pos));
                }
            }
        }
        RunIndex { sources, positions }
    }

    /// The longest block at the start of `hashes` that appears contiguously and in the
    /// same order in one earlier Original.
    fn longest(&self, hashes: &[u64]) -> Option<Run> {
        let mut best: Option<Run> = None;
        for &(src, start) in self.positions.get(hashes.first()?)? {
            let theirs = &self.sources[src].lines[start..];
            let len = hashes.iter().zip(theirs).take_while(|(a, b)| a == b).count();
            if best.as_ref().is_none_or(|b| len > b.len) {
                best = Some(Run { len, src, start });
            }
        }
        best
    }
}

/// Cleanup of the lines the model still sees. Sets `stripped` if characters were removed,
/// and `seen[i]` if line i comes out verbatim.
fn clean(lines: &[&str], orig_id: &str, stripped: &mut bool, seen: &mut [bool]) -> String {
    let joined = lines.join("\n");
    let ansi_free = strip_ansi(&joined);
    // Cleanup never adds or removes a line, so the two line up.
    for ((before, after), seen) in lines.iter().zip(ansi_free.split('\n')).zip(seen.iter_mut()) {
        *seen = after.trim_end() == *before;
        *stripped |= !*seen;
    }
    collapse_repeats(&ansi_free, orig_id, seen)
}

/// Says what cleanup removed, and carries the id of the Original (ADR-0001).
fn cleanup_marker(orig_id: &str) -> String {
    format!("[oink#{orig_id}: cleaned (ANSI codes, redraws, line endings or trailing spaces removed). Full text: `piggybank show {orig_id}`]")
}

/// Checks a proposed Run against the stored source Original, stores the elided block for
/// `piggybank show`, and returns its Marker. None if any stored bytes don't match.
fn marker(sess: &Session, src: u64, r: &Run, block: &[&str]) -> Option<String> {
    let stored = get_blob(&id(src))?;
    if !stored.split('\n').skip(r.start).take(r.len).eq(block.iter().copied()) {
        return None;
    }
    let text = block.join("\n");
    let h = fnv(text.as_bytes());
    put_blob(h, &text);
    if !verified(get_blob(&id(h)).as_deref(), &text) {
        return None;
    }
    Some(format!(
        "[oink#{0}: {1} lines identical to earlier output of {2}, already in context. Full text: `piggybank show {0}`]",
        id(h),
        r.len,
        sess.full.get(&src)?.label
    ))
}

/// Replaces Runs in the Original with Markers and cleans what is left between them.
/// Adds the cleanup Marker if cleanup removed characters. Sets `seen` for lines shown verbatim.
fn elide_runs(
    sess: &Session,
    lines: &[&str],
    hashes: &[u64],
    run: usize,
    orig_id: &str,
    seen: &mut [bool],
) -> String {
    let sources = sess.sources();
    let index = RunIndex::new(&sources, hashes);
    let mut out: Vec<String> = Vec::new();
    let (mut kept, mut i) = (0, 0);
    let mut stripped = false;
    while i < lines.len() {
        let found = substantive(lines[i])
            .then(|| index.longest(&hashes[i..]))
            .flatten()
            .filter(|r| lines[i..i + r.len].iter().filter(|l| substantive(l)).count() >= run);
        let found = found.and_then(|r| {
            let src = sources[r.src].hash;
            Some((marker(sess, src, &r, &lines[i..i + r.len])?, r.len))
        });
        let Some((m, len)) = found else {
            i += 1;
            continue;
        };
        if kept < i {
            out.push(clean(&lines[kept..i], orig_id, &mut stripped, &mut seen[kept..i]));
        }
        out.push(m);
        i += len;
        kept = i;
    }
    if kept < lines.len() {
        out.push(clean(&lines[kept..], orig_id, &mut stripped, &mut seen[kept..]));
    }
    let mut out = out.join("\n");
    if stripped {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&cleanup_marker(orig_id));
    }
    out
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

    // Store the Original for `piggybank show`. A hit must compare against what was
    // stored earlier, so only a first sight writes.
    if !sess.full.contains_key(&h) {
        put_blob(h, input);
    }
    // Whole-output and cleanup Markers point at this id: on a mismatch, emit no Marker.
    if !verified(get_blob(&id(h)).as_deref(), input) {
        sess.touch();
        return None;
    }

    // Whole-output dedup matches on Original hash.
    if let Some(e) = sess.full.get(&h) {
        sess.touch();
        let shown = if e.verbatim { "already in context" } else { "which was shown shortened" };
        let m = format!(
            "[oink#{0}: identical to earlier output of {1}, {shown}. Full text: `piggybank show {0}`]",
            id(h),
            e.label
        );
        return Some(m);
    }

    let lines: Vec<&str> = input.split('\n').collect();
    let mut hashes = line_hashes(&lines);
    let mut seen = vec![false; lines.len()];
    // Read tools: never cleaned or partly elided.
    let out = (!cfg.is_read).then(|| elide_runs(sess, &lines, &hashes, cfg.run, &id(h), &mut seen));
    // Not worth it unless the result, Markers included, is shorter than the Original.
    let out = out.filter(|out| out.len() < input.len());
    if out.is_some() {
        for (hash, seen) in hashes.iter_mut().zip(seen) {
            if !seen {
                *hash = HIDDEN;
            }
        }
    }
    sess.record_full(h, label, out.is_none());
    sess.record_source(&Source { hash: h, lines: hashes });
    out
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
        let out = collapse_repeats(s, "abc123", &mut [true; 6]);
        assert!(out.contains("[oink#abc123: line above repeated 3 more times"), "{out}");
        assert!(out.starts_with("a\nwarn x\n[oink#"), "{out}");
        assert_eq!(collapse_repeats("x\nx\ny", "abc123", &mut [true; 3]), "x\nx\ny");
    }

    /// PIGGY_HOME is process-wide, so tests that use it hold this lock while they run.
    fn test_home() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!(
            "piggy-unit-{}-{}",
            // Test thread names contain "::", which Windows rejects in a path.
            std::thread::current().name().unwrap_or("t").replace(':', "-"),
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
        let original = "\x1b[32mok line 1\x1b[0m\n10%\r50%\r100%\ndone\n".repeat(8)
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

    fn cases(n: std::ops::Range<usize>) -> Vec<String> {
        n.map(|i| format!("test case_{i:03} ... ok")).collect()
    }

    fn longest(sources: &[&[String]], current: &[String]) -> Option<(usize, usize, usize)> {
        let hashes = |l: &[String]| line_hashes(&l.iter().map(String::as_str).collect::<Vec<_>>());
        let indexed: Vec<Source> = sources.iter().map(|s| Source { hash: 0, lines: hashes(s) }).collect();
        let current = hashes(current);
        let found = RunIndex::new(&indexed, &current).longest(&current);
        found.map(|r| (r.src, r.start, r.len))
    }

    #[test]
    fn run_is_the_longest_block_in_one_earlier_original() {
        let (a, b) = (cases(0..10), cases(10..20));
        // Spans both sources: only the part inside one of them counts.
        assert_eq!(longest(&[&a, &b], &cases(5..20)), Some((0, 5, 5)));
        assert_eq!(longest(&[&a, &b], &cases(10..20)), Some((1, 0, 10)));
        let reversed: Vec<String> = a.iter().rev().cloned().collect();
        assert_eq!(longest(&[&a], &reversed), Some((0, 9, 1)));
        assert_eq!(longest(&[&a], &cases(40..50)), None);
    }

    #[test]
    fn short_and_blank_lines_are_neutral() {
        assert!(!substantive("") && !substantive("   }") && !substantive("\x1b[32mok\x1b[0m"));
        assert!(substantive("test case_000 ... ok"));
    }
}
