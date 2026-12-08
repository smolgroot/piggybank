//! Hook adapters. Reads one event from stdin, detects the harness by payload shape,
//! writes a replacement on stdout or nothing at all. Always exits 0: a broken hook
//! must never break the agent (fail open).

use crate::dedup::{process, Config};
use crate::store::{log_stat, session_key, Session};
use serde_json::{json, Value};
use std::io::Read;

const SKIP: &[&str] = &[
    "edit", "write", "notebook", "askuser", "ask_user", "exitplan", "exit_plan", "todo",
];

pub fn skip_tool(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    SKIP.iter().any(|k| n.contains(k))
}

/// The Claude Code tools whose output may be changed; MCP tools (`mcp__*`) may too.
const CLAUDE_DEDUP: &[&str] = &["Bash", "Read", "Grep", "Glob", "WebFetch", "WebSearch", "Task", "Agent"];

/// The hook sees every tool so that each call is logged. Claude Code's built-in tools are
/// capitalised, and any of those not listed is only logged. Lowercase names come from other
/// harnesses sharing this payload shape (Copilot) and are left to `skip_tool`.
fn log_only(tool: &str) -> bool {
    tool.starts_with(|c: char| c.is_ascii_uppercase()) && !CLAUDE_DEDUP.contains(&tool)
}

pub fn label(tool: &str, args: &Value) -> String {
    let args = match args {
        Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
        v => v.clone(),
    };
    let arg = ["command", "file_path", "path", "pattern", "url", "query"]
        .iter()
        .find_map(|k| args.get(*k).and_then(Value::as_str))
        .unwrap_or("");
    let arg: String = arg
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(60)
        .collect();
    if arg.is_empty() {
        tool.to_string()
    } else {
        format!("{tool} `{arg}`")
    }
}

struct Ctx<'a> {
    /// None means count the bytes only: skipped tool, failed result, or unusable state.
    sess: Option<Session>,
    tool: &'a str,
    label: String,
    before: usize,
    after: usize,
}

impl Ctx<'_> {
    fn text(&mut self, s: &mut String) -> bool {
        let cfg = Config::for_tool(self.tool);
        self.before += s.len();
        let new = self.sess.as_mut().and_then(|sess| process(sess, &self.label, s, &cfg));
        match new {
            Some(new) => {
                self.after += new.len();
                *s = new;
                true
            }
            None => {
                self.after += s.len();
                false
            }
        }
    }

    /// Walk a tool response in its own shape and rewrite text fields in place.
    /// Covers Bash {stdout,stderr}, Read {file:{content}}, Grep {content},
    /// MCP content blocks [{type:text,text}], and plain strings.
    fn walk(&mut self, v: &mut Value, depth: u8) -> bool {
        if depth > 3 {
            return false;
        }
        match v {
            Value::String(s) => self.text(s),
            Value::Array(a) => {
                let mut ch = false;
                for e in a.iter_mut() {
                    if e.get("type").and_then(Value::as_str) == Some("text") {
                        if let Some(Value::String(s)) = e.get_mut("text") {
                            ch |= self.text(s);
                        }
                    }
                }
                ch
            }
            Value::Object(m) => {
                let mut ch = false;
                for k in ["stdout", "stderr", "content", "output", "result", "text", "file"] {
                    if let Some(f) = m.get_mut(k) {
                        ch |= self.walk(f, depth + 1);
                    }
                }
                ch
            }
            _ => false,
        }
    }
}

pub fn run() {
    let _ = std::panic::catch_unwind(inner);
}

fn inner() {
    if std::env::var("PIGGY_OFF").map(|v| v == "1").unwrap_or(false) {
        return;
    }
    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(&raw) else { return };
    if let Some(out) = handle(v) {
        println!("{out}");
    }
}

/// Pure-ish entry point (state on disk), used by tests.
pub fn handle(v: Value) -> Option<Value> {
    if v.get("toolResult").is_some() {
        copilot(&v)
    } else if v.get("tool_name").is_some() {
        claude_style(v)
    } else {
        None
    }
}

/// Claude Code PostToolUse, and the VS Code-compatible PascalCase format Copilot also accepts.
fn claude_style(mut v: Value) -> Option<Value> {
    // Moved out, not cloned: it can be megabytes.
    let mut resp = v.get_mut("tool_response").map(Value::take).unwrap_or(Value::Null);
    let tool = v.get("tool_name")?.as_str()?;
    let sid = v.get("session_id").and_then(Value::as_str).unwrap_or("default");
    let key = session_key(sid, v.get("agent_id").and_then(Value::as_str));
    let mut cx = Ctx {
        sess: (!skip_tool(tool) && !log_only(tool)).then(|| Session::open(&key).ok()).flatten(),
        tool,
        label: label(tool, v.get("tool_input").unwrap_or(&Value::Null)),
        before: 0,
        after: 0,
    };
    let changed = cx.walk(&mut resp, 0);
    let id = v.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
    log_stat(&key, tool, id, cx.before, cx.after);
    if !changed {
        return None;
    }
    let event = v
        .get("hook_event_name")
        .and_then(Value::as_str)
        .unwrap_or("PostToolUse");
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": event,
            "updatedToolOutput": resp
        }
    }))
}

/// GitHub Copilot CLI / cloud agent camelCase postToolUse.
fn copilot(v: &Value) -> Option<Value> {
    let tool = v.get("toolName")?.as_str()?;
    let res = v.get("toolResult")?;
    let success = res.get("resultType").and_then(Value::as_str) == Some("success");
    let sid = v.get("sessionId").and_then(Value::as_str).unwrap_or("default");
    let key = session_key(sid, None);
    let mut text = res.get("textResultForLlm").and_then(Value::as_str).unwrap_or("").to_string();
    let mut cx = Ctx {
        sess: (success && !skip_tool(tool)).then(|| Session::open(&key).ok()).flatten(),
        tool,
        label: label(tool, v.get("toolArgs").unwrap_or(&Value::Null)),
        before: 0,
        after: 0,
    };
    let changed = cx.text(&mut text);
    log_stat(&key, tool, "", cx.before, cx.after);
    if !changed {
        return None;
    }
    let mut new = res.clone();
    new["textResultForLlm"] = Value::String(text);
    Some(json!({ "modifiedResult": new }))
}
