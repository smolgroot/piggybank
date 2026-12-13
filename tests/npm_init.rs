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
        .env_remove("CLICOLOR_FORCE")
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
    let printed = stdout
        .lines()
        .find_map(|l| l.split_once("binary copied → ").map(|(_, rest)| rest.trim()))
        .unwrap_or_else(|| panic!("init should print where it copied the binary: {stdout}"));
    assert_eq!(PathBuf::from(printed).canonicalize().unwrap(), p.canonicalize().unwrap(), "{stdout}");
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

fn run_init(bin: &Path, home: &Path, bin_dir: &Path, path_env: &str, args: &[&str]) -> (String, String) {
    let out = Command::new(bin)
        .env_remove("CLICOLOR_FORCE")
        .arg("init")
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("COPILOT_HOME", home.join(".copilot"))
        .env("PIGGY_BIN_DIR", bin_dir)
        .env("PATH", path_env)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

#[cfg(unix)]
#[test]
fn upgrade_over_existing_binary_prints_both_versions() {
    use std::os::unix::fs::PermissionsExt;
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("upgrade");
    let bin = place_binary(&h, NM);
    let dest_dir = h.join("stable");
    std::fs::create_dir_all(&dest_dir).unwrap();
    let old = dest_dir.join("piggybank");
    std::fs::write(&old, "#!/bin/sh\necho piggybank 0.0.1\n").unwrap();
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (out, _) = run_init(&bin, &h, &dest_dir, "/usr/bin:/bin", &["claude"]);
    let new = env!("CARGO_PKG_VERSION");
    assert!(out.contains("0.0.1") && out.contains(new), "{out}");
    let v = Command::new(&old).arg("version").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&v.stdout).trim(), format!("piggybank {new}"));
    let leftovers: Vec<_> = std::fs::read_dir(&dest_dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(leftovers.len(), 1, "temp file left behind: {leftovers:?}");
}

#[test]
fn warns_when_bin_dir_is_not_on_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("nopath");
    let bin = place_binary(&h, NM);
    let dest = h.join("stable");
    let (out, err) = run_init(&bin, &h, &dest, "", &["claude"]);
    let all = format!("{out}{err}");
    assert!(all.contains("PATH") && all.contains(dest.to_str().unwrap()), "{all}");
}

#[test]
fn no_warning_when_bin_dir_is_on_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("onpath");
    let bin = place_binary(&h, NM);
    let dest = h.join("stable");
    let p = std::env::join_paths([dest.clone()]).unwrap();
    let (out, err) = run_init(&bin, &h, &dest, p.to_str().unwrap(), &["claude"]);
    assert!(!format!("{out}{err}").contains("PATH"), "{out}{err}");
}

#[test]
fn remove_unhooks_prints_binary_path_and_keeps_it() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let h = tmp("remove");
    let bin = place_binary(&h, NM);
    let dest = h.join("stable");
    run_init(&bin, &h, &dest, "", &["claude"]);
    let copied = dest.join(format!("piggybank{}", std::env::consts::EXE_SUFFIX));
    let (out, _) = run_init(&bin, &h, &dest, "", &["claude", "--remove"]);
    assert!(copied.exists());
    assert!(out.contains(copied.to_str().unwrap()), "{out}");
    assert!(!out.contains("node_modules"), "{out}");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(h.join(".claude/settings.json")).unwrap()).unwrap();
    assert!(!v.to_string().contains("piggybank"), "{v}");
}
