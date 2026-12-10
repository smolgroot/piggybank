//! `piggybank init`: wire the hook (and the skill) into each harness. Idempotent; backs up
//! any settings file it changes; never overwrites a file it cannot parse.

use crate::store::home_dir;
use crate::ui;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const SKILL: &str = include_str!("../skills/piggybank/SKILL.md");

fn is_ours(cmd: &str) -> bool {
    ["piggybank hook", "piggybank\" hook", "piggybank.exe hook", "piggybank.exe\" hook", "piggybank reset", "piggybank\" reset", "piggybank.exe reset", "piggybank.exe\" reset"]
        .iter()
        .any(|p| cmd.contains(p))
}

/// The binary name on this OS.
fn exe_name() -> String {
    format!("piggybank{}", std::env::consts::EXE_SUFFIX)
}

/// The path the hook commands register: the copy made by `copy_out_of_node_modules` if any,
/// else this binary.
fn registered_exe(copied: Option<String>) -> String {
    copied.or_else(|| own_path().map(|p| p.to_string_lossy().into_owned())).unwrap_or_else(|| "piggybank".into())
}

fn own_path() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.canonicalize().ok())
}

fn in_node_modules(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str() == "node_modules")
}

/// Where `install.sh` puts the binary: `PIGGY_BIN_DIR`, else `~/.local/bin`
/// (`%LOCALAPPDATA%\piggybank\bin` on Windows).
fn bin_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("PIGGY_BIN_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        let l = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| home_dir().map(|h| h.join("AppData").join("Local")))?;
        return Some(l.join("piggybank").join("bin"));
    }
    home_dir().map(|h| h.join(".local").join("bin"))
}

/// The version an existing binary reports, if it exists and runs.
fn installed_version(p: &Path) -> Option<String> {
    if !p.exists() {
        return None;
    }
    let out = std::process::Command::new(p).arg("version").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    Some(s.trim().trim_start_matches("piggybank").trim().to_string()).filter(|v| !v.is_empty()).or(Some("unknown".into()))
}

/// Writes a temporary file beside `dest` and renames it into place, so a concurrent hook
/// call never runs a half-written binary. Windows cannot replace a running executable, so
/// the old file is moved aside first.
fn replace_binary(src: &Path, dest: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| format!("cannot copy to {}: {e}", dest.display());
    let tmp = dest.with_extension(format!("tmp{}", std::process::id()));
    fs::copy(src, &tmp).map_err(err)?;
    if cfg!(windows) && dest.exists() {
        let aside = dest.with_extension("old");
        let _ = fs::remove_file(&aside);
        if let Err(e) = fs::rename(dest, &aside) {
            let _ = fs::remove_file(&tmp);
            return Err(err(e));
        }
        return match fs::rename(&tmp, dest) {
            Ok(()) => {
                let _ = fs::remove_file(&aside);
                Ok(())
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                let _ = fs::rename(&aside, dest);
                Err(err(e))
            }
        };
    }
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        err(e)
    })
}

/// Trailing separators ignored; case-insensitive on Windows.
fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.components().collect::<PathBuf>().to_string_lossy().into_owned();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    norm(a) == norm(b)
}

fn warn_if_off_path(dir: &Path) {
    let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| same_dir(&d, dir)));
    if !on_path {
        println!("{}", ui::out().warn(format!("add {} to your PATH so the agent can run `piggybank show`", dir.display())));
    }
}

/// Run from node_modules (npm / npx), the binary's own path will vanish: copy it to a
/// stable directory and register that copy instead (ADR-0003).
fn copy_out_of_node_modules() -> Result<Option<String>, String> {
    let Some(me) = own_path().filter(|p| in_node_modules(p)) else { return Ok(None) };
    let dir = bin_dir().ok_or("no HOME")?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let dest = dir.join(exe_name());
    let old = installed_version(&dest);
    replace_binary(&me, &dest)?;
    match old {
        Some(o) if o == env!("CARGO_PKG_VERSION") => println!("{}", ui::out().done(&format!("binary {o} reinstalled"), dest.display())),
        Some(o) => println!("{}", ui::out().done(&format!("binary {o} replaced by {}", env!("CARGO_PKG_VERSION")), dest.display())),
        None => println!("{}", ui::out().done("binary copied", dest.display())),
    }
    warn_if_off_path(&dir);
    Ok(Some(dest.canonicalize().unwrap_or(dest).to_string_lossy().into_owned()))
}

fn quoted(exe: &str, args: &str) -> String {
    if exe.contains(' ') {
        format!("\"{exe}\" {args}")
    } else {
        format!("{exe} {args}")
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s)
            .map_err(|e| format!("{} is not valid JSON ({e}); not touching it", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        // Not UTF-8, or unreadable: writing over it would lose its bytes.
        Err(e) => Err(format!("cannot read {} ({e}); not touching it", path.display())),
    }
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let _ = fs::copy(path, path.with_extension("json.piggy-bak"));
    }
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    fs::write(path, s + "\n").map_err(|e| e.to_string())
}

fn write_skill(dir: PathBuf, remove: bool) {
    let d = dir.join("piggybank");
    if remove {
        if fs::remove_dir_all(&d).is_ok() {
            println!("{}", ui::out().done("skill removed", d.display()));
        }
    } else if fs::create_dir_all(&d).is_ok() && fs::write(d.join("SKILL.md"), SKILL).is_ok() {
        println!("{}", ui::out().done("skill installed", d.join("SKILL.md").display()));
    }
}

fn base(project: bool) -> Result<PathBuf, String> {
    if project {
        std::env::current_dir().map_err(|e| e.to_string())
    } else {
        home_dir().ok_or_else(|| "no HOME".to_string())
    }
}

fn claude(project: bool, remove: bool, exe: &str) -> Result<(), String> {
    let root = base(project)?.join(".claude");
    let path = root.join("settings.json");
    let mut v = read_json(&path)?;
    if !v.is_object() {
        return Err(format!("{} is not a JSON object", path.display()));
    }
    let hooks = v
        .as_object_mut()
        .unwrap()
        .entry("hooks")
        .or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("settings.hooks is not an object")?;
    let wanted = [
        // No matcher: every call must be logged, or `bill` reports it as never ran.
        // Which outputs may change is decided in the hook.
        ("PostToolUse", "", quoted(exe, "hook")),
        // Compaction drops the originals from context: forget them so we never point at nothing.
        ("PreCompact", "", quoted(exe, "reset --hook")),
    ];
    for (event, matcher, cmd) in wanted {
        let arr = hooks.entry(event).or_insert_with(|| json!([]));
        let Some(arr) = arr.as_array_mut() else { continue };
        arr.retain(|g| {
            !g.get("hooks")
                .and_then(Value::as_array)
                .map(|hs| hs.iter().any(|h| h.get("command").and_then(Value::as_str).is_some_and(is_ours)))
                .unwrap_or(false)
        });
        if !remove {
            let mut g = Map::new();
            if !matcher.is_empty() {
                g.insert("matcher".into(), json!(matcher));
            }
            g.insert("hooks".into(), json!([{ "type": "command", "command": cmd, "timeout": 10 }]));
            arr.push(Value::Object(g));
        }
    }
    hooks.retain(|_, v| v.as_array().map(|a| !a.is_empty()).unwrap_or(true));
    write_json(&path, &v)?;
    println!("{}", ui::out().done(if remove { "claude unhooked" } else { "claude hooked" }, path.display()));
    write_skill(root.join("skills"), remove);
    Ok(())
}

fn copilot(project: bool, remove: bool, exe: &str) -> Result<(), String> {
    let (hooks_dir, skills_dir) = if project {
        let b = base(true)?;
        (b.join(".github").join("hooks"), b.join(".github").join("skills"))
    } else {
        let h = std::env::var_os("COPILOT_HOME")
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|h| h.join(".copilot")))
            .ok_or("no HOME")?;
        (h.join("hooks"), h.join("skills"))
    };
    let path = hooks_dir.join("piggybank.json");
    if remove {
        let _ = fs::remove_file(&path);
    } else {
        let cmd = quoted(exe, "hook");
        let v = json!({
            "version": 1,
            "hooks": { "postToolUse": [
                { "type": "command", "bash": cmd, "powershell": cmd, "timeoutSec": 10 }
            ]}
        });
        write_json(&path, &v)?;
    }
    println!("{}", ui::out().done(if remove { "copilot unhooked" } else { "copilot hooked" }, path.display()));
    write_skill(skills_dir, remove);
    Ok(())
}

pub fn run(args: &[String]) -> i32 {
    let target = args.iter().find(|a| !a.starts_with("--")).map(String::as_str).unwrap_or("auto");
    let project = args.iter().any(|a| a == "--project");
    let remove = args.iter().any(|a| a == "--remove");
    let home = home_dir().unwrap_or_default();
    let t = ui::out();
    let (do_claude, do_copilot) = match target {
        "claude" => (true, false),
        "copilot" => (false, true),
        "all" => (true, true),
        "auto" => {
            let c = home.join(".claude").exists();
            let p = home.join(".copilot").exists() || std::env::var_os("COPILOT_HOME").is_some();
            if !c && !p {
                print!("{}", t.banner());
                println!("{}", t.warn("no ~/.claude or ~/.copilot found. Run `piggybank init claude` or `piggybank init copilot`."));
                return 0;
            }
            (c, p)
        }
        other => {
            ui::error(format!("unknown harness '{other}' (claude | copilot | all | auto)"));
            return 2;
        }
    };
    print!("{}", t.banner());
    let mut copied = None;
    if remove {
        // Only a node_modules run has a copy we made; say where it is, if it is still there.
        if own_path().is_some_and(|p| in_node_modules(&p)) {
            if let Some(p) = bin_dir().map(|d| d.join(exe_name())).filter(|p| p.exists()) {
                println!("{} {}", t.warn("binary left in place (remove it yourself if you want it gone)"), t.arrow(p.display()));
            }
        }
    } else {
        match copy_out_of_node_modules() {
            Ok(c) => copied = c,
            Err(e) => {
                ui::error(&e);
                return 1;
            }
        }
    }
    let exe = registered_exe(copied);
    let mut code = 0;
    for (on, f) in [(do_claude, claude as fn(bool, bool, &str) -> Result<(), String>), (do_copilot, copilot)] {
        if on {
            if let Err(e) = f(project, remove, &exe) {
                ui::error(&e);
                code = 1;
            }
        }
    }
    if code == 0 && !remove {
        println!("\n{}", t.paint(ui::CREAM, "Done. Restart your agent. `piggybank stats` shows hook activity."));
    }
    code
}
