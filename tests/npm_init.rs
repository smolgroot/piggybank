//! `init` run from a binary inside node_modules / the npx cache copies itself out and
//! registers the copy (ADR-0003). Seam: the built binary, run with a temporary HOME.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Copying an executable while another thread forks fails with ETXTBSY; run one test at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("piggy-npm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Copies the built binary to `<root>/<rel>/piggybank[.exe]` and returns that path.
fn place_binary(root: &Path, rel: &str) -> PathBuf {
    let dir = root.join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    let dst = dir.join(format!("piggybank{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_piggybank"), &dst).unwrap();
    dst
}

/// Runs `init <target>` with `bin` under a temp HOME; returns (stdout, hook command).
fn init_from(bin: &Path, home: &Path, bin_dir: Option<&Path>, target: &str) -> (String, String) {
    let mut c = Command::new(bin);
    c.args(["init", target])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("LOCALAPPDATA", home.join("AppData").join("Local"))
        .env("COPILOT_HOME", home.join(".copilot"))
        .env_remove("PIGGY_BIN_DIR");
    if let Some(d) = bin_dir {
        c.env("PIGGY_BIN_DIR", d);
    }
    let out = c.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let file = if target == "claude" { home.join(".claude/settings.json") } else { home.join(".copilot/hooks/piggybank.json") };
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let cmd = if target == "claude" {
        v["hooks"]["PostToolUse"][0]["hooks"][0]["command"].as_str().unwrap().to_string()
    } else {
        v["hooks"]["postToolUse"][0]["bash"].as_str().unwrap().to_string()
    };
    (String::from_utf8(out.stdout).unwrap(), cmd)
}

fn hook_exe(cmd: &str) -> PathBuf {
    PathBuf::from(cmd.trim_end_matches(" hook").trim_matches('"'))
}

fn assert_copied_and_runs(cmd: &str, expected_dir: &Path, stdout: &str) {
    let p = hook_exe(cmd);
    assert_eq!(p.parent().unwrap().canonicalize().unwrap(), expected_dir.canonicalize().unwrap(), "{cmd}");
    assert!(Command::new(&p).arg("version").output().unwrap().status.success());
    assert!(stdout.contains(p.to_str().unwrap()), "init should print where it copied the binary: {stdout}");
}

const NM: &str = "proj/node_modules/@smolgroot/piggybank-linux-x64/bin";

#[test]
fn copies_binary_to_piggy_bin_dir() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("bindir");
    let bin = place_binary(&h, NM);
    let dest = h.join("stable");
    let (out, cmd) = init_from(&bin, &h, Some(&dest), "claude");
    assert_copied_and_runs(&cmd, &dest, &out);
}

#[test]
fn defaults_to_the_install_sh_directory_under_home() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("default");
    let bin = place_binary(&h, NM);
    let (out, cmd) = init_from(&bin, &h, None, "claude");
    let expected = if cfg!(windows) { h.join("AppData").join("Local").join("piggybank").join("bin") } else { h.join(".local").join("bin") };
    assert_copied_and_runs(&cmd, &expected, &out);
}

#[test]
fn works_from_an_npx_cache_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("npx");
    let bin = place_binary(&h, ".npm/_npx/abc123/node_modules/@smolgroot/piggybank-linux-x64/bin");
    let dest = h.join("stable");
    let (out, cmd) = init_from(&bin, &h, Some(&dest), "claude");
    assert_copied_and_runs(&cmd, &dest, &out);
}

#[test]
fn copilot_registers_the_copied_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("copilot");
    let bin = place_binary(&h, NM);
    let dest = h.join("stable");
    let (out, cmd) = init_from(&bin, &h, Some(&dest), "copilot");
    assert_copied_and_runs(&cmd, &dest, &out);
}

#[test]
fn outside_node_modules_registers_its_own_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("regression");
    let bin = place_binary(&h, "tools/bin");
    let dest = h.join("stable");
    let (_, cmd) = init_from(&bin, &h, Some(&dest), "claude");
    assert_eq!(hook_exe(&cmd), bin.canonicalize().unwrap());
    assert!(!dest.exists());
}
