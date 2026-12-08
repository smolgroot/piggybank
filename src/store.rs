//! On-disk state: per-session index of seen outputs and their lines, global blob store, stats log.
//! Append-only files, so a crash or a concurrent hook can never corrupt anything important.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn root() -> PathBuf {
    if let Some(p) = std::env::var_os("PIGGY_HOME") {
        return PathBuf::from(p);
    }
    if let Some(p) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(p).join("piggybank");
    }
    home_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(".cache")
        .join("piggybank")
}

/// FNV-1a 64. Stable across versions and platforms; no dependency needed.
pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Short public id used in markers and `piggybank show`.
pub fn id(h: u64) -> String {
    format!("{:010x}", h >> 24)
}

/// An id made safe for a file name. If anything had to be dropped, a hash of the whole id
/// is appended after a '~' (never kept from input), so distinct ids stay distinct.
pub fn sanitize(session: &str) -> String {
    if session.is_empty() {
        return "default".into();
    }
    let s: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect();
    if s == session {
        s
    } else {
        format!("{}~{:016x}", &s[..s.len().min(63)], fnv(session.as_bytes()))
    }
}

/// The key of a Session: the session_id, plus the agent_id for a subagent.
/// `sanitize` never emits '.', so the separator is unambiguous.
pub fn session_key(session: &str, agent: Option<&str>) -> String {
    match agent {
        Some(a) if !a.is_empty() => format!("{}.{}", sanitize(session), sanitize(a)),
        _ => sanitize(session),
    }
}

pub struct Entry {
    pub label: String,
    /// The model was shown this output unchanged, not cleaned or partly elided.
    pub verbatim: bool,
}

/// An earlier Original, as indexed for Run dedup.
pub struct Source {
    pub hash: u64,
    /// One hash per line of the Original, in order. `HIDDEN` where the model never saw it.
    pub lines: Vec<u64>,
}

/// Stands for a line that was elided or altered, so no Run can include it.
pub const HIDDEN: u64 = 0;

pub struct Session {
    dir: PathBuf,
    pub full: HashMap<u64, Entry>,
}

fn append(path: &PathBuf, text: &str) -> io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())
}

impl Session {
    /// `key` comes from `session_key`.
    pub fn open(key: &str) -> io::Result<Self> {
        let dir = root().join("sessions").join(key);
        // After an idle gap the agent may have cleared old tool results on its own
        // (Claude Code's time-based microcompact). Forget them too, so a marker never
        // claims something is "already in context" when it is not.
        let ttl_min: u64 = std::env::var("PIGGY_IDLE_MIN").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        if let Ok(age) = fs::metadata(dir.join("index"))
            .and_then(|m| m.modified())
            .map(|t| t.elapsed().unwrap_or_default())
        {
            if ttl_min > 0 && age.as_secs() > ttl_min * 60 {
                let _ = fs::remove_dir_all(&dir);
            }
        }
        fs::create_dir_all(&dir)?;
        let mut full = HashMap::new();
        if let Ok(idx) = fs::read_to_string(dir.join("index")) {
            for l in idx.lines() {
                let mut p = l.splitn(3, '\t');
                if let (Some(h), Some(verbatim), Some(label)) = (p.next(), p.next(), p.next()) {
                    if let Ok(h) = u64::from_str_radix(h, 16) {
                        let verbatim = verbatim == "1";
                        full.insert(h, Entry { label: label.to_string(), verbatim });
                    }
                }
            }
        }
        Ok(Session { dir, full })
    }

    /// The earlier Originals, in the order they were seen. Read only when a call
    /// looks for Runs, so a Whole-output dedup never pays for it.
    ///
    /// Records are binary: source hash, line count, line hashes, all little-endian u64.
    /// A damaged file can only lose or misplace candidates, which verify-on-hit rejects.
    pub fn sources(&self) -> Vec<Source> {
        let bytes = fs::read(self.dir.join("runs")).unwrap_or_default();
        let (chunks, _) = bytes.as_chunks::<8>();
        let mut words = chunks.iter().map(|c| u64::from_le_bytes(*c));
        let mut sources = Vec::new();
        while let (Some(hash), Some(n)) = (words.next(), words.next()) {
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            sources.push(Source { hash, lines: words.by_ref().take(n).collect() });
        }
        sources
    }

    pub fn record_full(&mut self, h: u64, label: &str, verbatim: bool) {
        if self.full.contains_key(&h) {
            self.touch();
            return;
        }
        let label = label.replace(char::is_control, " ");
        let line = format!("{h:016x}\t{}\t{label}\n", u8::from(verbatim));
        let _ = append(&self.dir.join("index"), &line);
        self.full.insert(h, Entry { label, verbatim });
    }

    /// Mark the session active (the idle clock runs from the index file's mtime).
    pub fn touch(&self) {
        let _ = append(&self.dir.join("index"), "");
        if let Ok(f) = OpenOptions::new().append(true).open(self.dir.join("index")) {
            let _ = f.set_modified(SystemTime::now());
        }
    }

    pub fn record_source(&self, source: &Source) {
        let hs = &source.lines;
        let mut rec = Vec::with_capacity((hs.len() + 2) * 8);
        for w in [source.hash, hs.len() as u64].iter().chain(hs) {
            rec.extend_from_slice(&w.to_le_bytes());
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(self.dir.join("runs")) {
            let _ = f.write_all(&rec);
        }
    }
}

pub fn put_blob(h: u64, text: &str) {
    let dir = root().join("blobs");
    let path = dir.join(format!("{}.txt", id(h)));
    if path.exists() {
        return;
    }
    let _ = fs::create_dir_all(&dir).and_then(|_| fs::write(&path, text));
}

pub fn get_blob(id: &str) -> Option<String> {
    let id: String = id.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    fs::read_to_string(root().join("blobs").join(format!("{id}.txt"))).ok()
}

/// One call in the hook log, stats.tsv.
#[derive(Debug, PartialEq)]
pub struct LogRecord {
    pub ts: u64,
    /// The Session key, already safe (from `session_key`).
    pub key: String,
    pub tool: String,
    /// Empty when the event has none.
    pub tool_use_id: String,
    /// Bytes of output before and after piggybank.
    pub before: u64,
    pub after: u64,
}

impl LogRecord {
    fn to_line(&self) -> String {
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            self.ts,
            self.key,
            clean(&self.tool),
            self.before,
            self.after,
            clean(&self.tool_use_id)
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let mut f = line.split('\t');
        Some(LogRecord {
            ts: f.next()?.parse().unwrap_or(0),
            key: f.next()?.to_string(),
            tool: f.next()?.to_string(),
            before: f.next()?.parse().unwrap_or(0),
            after: f.next()?.parse().unwrap_or(0),
            tool_use_id: f.next().unwrap_or("").to_string(),
        })
    }
}

fn log_path() -> PathBuf {
    root().join("stats.tsv")
}

pub fn read_log() -> Vec<LogRecord> {
    let data = fs::read_to_string(log_path()).unwrap_or_default();
    data.lines().filter_map(LogRecord::parse).collect()
}

pub fn log_stat(key: &str, tool: &str, tool_use_id: &str, before: usize, after: usize) {
    let record = LogRecord {
        ts: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        key: key.to_string(),
        tool: tool.to_string(),
        tool_use_id: tool_use_id.to_string(),
        before: before as u64,
        after: after as u64,
    };
    let _ = fs::create_dir_all(root());
    let _ = append(&log_path(), &record.to_line());
}

/// Forget the main Session and all of its subagent Sessions.
pub fn reset_session(session: &str) {
    let main = sanitize(session);
    let subagents = format!("{main}.");
    let Ok(entries) = fs::read_dir(root().join("sessions")) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if *name == *main || name.starts_with(&subagents) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

pub fn reset_all() {
    let _ = fs::remove_dir_all(root().join("sessions"));
    let _ = fs::remove_dir_all(root().join("blobs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_record_format() {
        let record = LogRecord {
            ts: 1700000000,
            key: "s1.a1".into(),
            tool: "Ba\tsh".into(),
            tool_use_id: "toolu_\n1".into(),
            before: 10,
            after: 4,
        };
        let line = record.to_line();
        assert_eq!(line, "1700000000\ts1.a1\tBash\t10\t4\ttoolu_1\n");
        let read = LogRecord::parse(line.trim_end_matches('\n')).unwrap();
        assert_eq!((read.tool.as_str(), read.tool_use_id.as_str()), ("Bash", "toolu_1"));
        assert_eq!(LogRecord::parse("0\ts\tbash\t3\t3\t").unwrap().tool_use_id, "");
        assert_eq!(LogRecord::parse("garbage"), None);
    }

    #[test]
    fn session_key_is_session_id_plus_agent_id() {
        assert_eq!(session_key("s-1_a", None), "s-1_a");
        assert_eq!(session_key("s1", Some("")), "s1");
        assert_eq!(session_key("s1", Some("a1")), "s1.a1");
        assert_eq!(session_key("", None), "default");
    }

    #[test]
    fn session_key_never_merges_distinct_ids() {
        let long = "x".repeat(80);
        let (a, b) = (format!("{long}a"), format!("{long}b"));
        assert_ne!(session_key(&a, None), session_key(&b, None), "truncated session_id");
        assert_ne!(session_key(&a, None), session_key(&long, None), "truncated vs exactly 80");
        assert_ne!(session_key("s", Some(&a)), session_key("s", Some(&b)), "truncated agent_id");
        assert_ne!(session_key("a.b", None), session_key("ab", None), "dropped characters");
        assert_ne!(session_key("a.b", None), session_key("a", Some("b")), "separator in the id");
        assert_ne!(session_key("!", None), session_key("default", None), "nothing left");
    }
}
