//! On-disk state: per-session index of piggybank outputs and their lines, global blob store, stats log.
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
}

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
                let mut p = l.splitn(2, '\t');
                if let (Some(h), Some(label)) = (p.next(), p.next()) {
                    if let Ok(h) = u64::from_str_radix(h, 16) {
                        full.insert(h, Entry { label: label.to_string() });
                    }
                }
            }
        }
        Ok(Session { dir, full })
    }

    /// Each earlier Original's hash and its line hashes, in order. Read only when a call
    /// looks for Runs, so a Whole-output dedup never pays for it.
    ///
    /// Records are binary: source hash, line count, line hashes, all little-endian u64.
    /// A damaged file can only lose or misplace candidates, which verify-on-hit rejects.
    pub fn lines(&self) -> Vec<(u64, Vec<u64>)> {
        let bytes = fs::read(self.dir.join("runs")).unwrap_or_default();
        let mut words = bytes
            .chunks_exact(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default()));
        let mut lines = Vec::new();
        while let (Some(src), Some(n)) = (words.next(), words.next()) {
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            lines.push((src, words.by_ref().take(n).collect()));
        }
        lines
    }

    pub fn record_full(&mut self, h: u64, label: &str) {
        if self.full.contains_key(&h) {
            self.touch();
            return;
        }
        let _ = append(&self.dir.join("index"), &format!("{h:016x}\t{label}\n"));
        self.full.insert(h, Entry { label: label.to_string() });
    }

    /// Mark the session active (the idle clock runs from the index file's mtime).
    pub fn touch(&self) {
        let _ = append(&self.dir.join("index"), "");
        if let Ok(f) = OpenOptions::new().append(true).open(self.dir.join("index")) {
            let _ = f.set_modified(SystemTime::now());
        }
    }

    pub fn record_lines(&self, src: u64, hs: &[u64]) {
        let mut rec = Vec::with_capacity((hs.len() + 2) * 8);
        for w in [src, hs.len() as u64].iter().chain(hs) {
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

/// One stats.tsv line. The Session key (already safe, from `session_key`) stays in column 2 (`bill` reads it); `tool_use_id`
/// is last and empty when the event has none.
fn log_record(ts: u64, key: &str, tool: &str, tool_use_id: &str, before: usize, after: usize) -> String {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    format!(
        "{ts}\t{key}\t{}\t{before}\t{after}\t{}\n",
        clean(tool),
        clean(tool_use_id)
    )
}

pub fn log_stat(key: &str, tool: &str, tool_use_id: &str, before: usize, after: usize) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = fs::create_dir_all(root());
    let _ = append(
        &root().join("stats.tsv"),
        &log_record(ts, key, tool, tool_use_id, before, after),
    );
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
        assert_eq!(
            log_record(1700000000, "s1.a1", "Ba\tsh", "toolu_\n1", 10, 4),
            "1700000000\ts1.a1\tBash\t10\t4\ttoolu_1\n"
        );
        assert_eq!(log_record(0, "s", "bash", "", 3, 3), "0\ts\tbash\t3\t3\t\n");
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
