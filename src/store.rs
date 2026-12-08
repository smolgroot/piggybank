//! On-disk state: per-session index of piggybank outputs and lines, global blob store, stats log.
//! Plain text files only, so a crash or a concurrent hook can never corrupt anything important.

use std::collections::{HashMap, HashSet};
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

pub fn sanitize(session: &str) -> String {
    let s: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect();
    if s.is_empty() {
        "default".into()
    } else {
        s
    }
}

pub struct Entry {
    pub label: String,
}

pub struct Session {
    dir: PathBuf,
    pub full: HashMap<u64, Entry>,
    pub lines: HashSet<u64>,
}

fn append(path: &PathBuf, text: &str) -> io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())
}

impl Session {
    pub fn open(session: &str) -> io::Result<Self> {
        let dir = root().join("sessions").join(sanitize(session));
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
        let mut lines = HashSet::new();
        if let Ok(ls) = fs::read_to_string(dir.join("lines")) {
            for l in ls.lines() {
                if let Ok(h) = u64::from_str_radix(l, 16) {
                    lines.insert(h);
                }
            }
        }
        Ok(Session { dir, full, lines })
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

    pub fn record_lines(&mut self, hs: &[u64]) {
        let mut buf = String::new();
        for h in hs {
            if self.lines.insert(*h) {
                buf.push_str(&format!("{h:016x}\n"));
            }
        }
        if !buf.is_empty() {
            let _ = append(&self.dir.join("lines"), &buf);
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

/// One stats.tsv line. The session key stays in column 2 (`bill` reads it); `tool_use_id`
/// is last and empty when the event has none.
fn log_record(ts: u64, session: &str, tool: &str, tool_use_id: &str, before: usize, after: usize) -> String {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    format!(
        "{ts}\t{}\t{}\t{before}\t{after}\t{}\n",
        sanitize(session),
        clean(tool),
        clean(tool_use_id)
    )
}

pub fn log_stat(session: &str, tool: &str, tool_use_id: &str, before: usize, after: usize) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = fs::create_dir_all(root());
    let _ = append(
        &root().join("stats.tsv"),
        &log_record(ts, session, tool, tool_use_id, before, after),
    );
}

pub fn reset_session(session: &str) {
    let _ = fs::remove_dir_all(root().join("sessions").join(sanitize(session)));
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
            log_record(1700000000, "s/1", "Ba\tsh", "toolu_\n1", 10, 4),
            "1700000000\ts1\tBash\t10\t4\ttoolu_1\n"
        );
        assert_eq!(log_record(0, "s", "bash", "", 3, 3), "0\ts\tbash\t3\t3\t\n");
    }
}
