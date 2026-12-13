#!/bin/sh
# Packs the real release binary into the host platform package, runs `npx @smolgroot/piggybank init claude` from the local tarballs with a temp HOME, and checks the registered hook binary lives outside node_modules and runs.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM
fail() { echo "npx test failed: $*" >&2; exit 1; }

plat="$(node -p 'process.platform + "-" + process.arch')"
pkgdir="$here/npm/platforms/$plat"
[ -d "$pkgdir" ] || fail "no platform package source for $plat"
exe=piggybank
[ "$(node -p process.platform)" = win32 ] && exe=piggybank.exe
bin="$here/target/release/$exe"
[ -f "$bin" ] || fail "build the release binary first (cargo build --release)"

stage="$work/stage"
mkdir -p "$stage" "$work/tgz" "$work/prefix" "$work/home" "$work/bin"
cp -R "$here/npm/piggybank" "$stage/main"
cp -R "$pkgdir" "$stage/plat"
cp "$bin" "$stage/plat/$exe"
chmod 755 "$stage/plat/$exe"

export HOME="$work/home" USERPROFILE="$work/home" PIGGY_BIN_DIR="$work/bin" npm_config_cache="$work/cache" npm_config_update_notifier=false
(cd "$stage/plat" && npm pack --pack-destination "$work/tgz" >/dev/null 2>&1) || fail "npm pack of platform package"
(cd "$stage/main" && npm pack --pack-destination "$work/tgz" >/dev/null 2>&1) || fail "npm pack of main package"
(cd "$work/prefix" && npm init -y >/dev/null 2>&1 && npm install --no-audit --no-fund "$work"/tgz/*.tgz >/dev/null 2>&1) || fail "npm install of tarballs"

(cd "$work/prefix" && npx --no-install @smolgroot/piggybank init claude) || fail "npx @smolgroot/piggybank init claude"

cmd="$(node -e '
const s = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
const out = [];
(function walk(v) {
  if (Array.isArray(v)) v.forEach(walk);
  else if (v && typeof v === "object") { if (typeof v.command === "string") out.push(v.command); Object.values(v).forEach(walk); }
})(s);
const c = out.find((x) => / hook/.test(x));
if (!c) process.exit(1);
console.log(c);
' "$work/home/.claude/settings.json")" || fail "no hook command in settings.json"

registered="$(node -e '
const c = process.argv[1];
const m = c.match(/^"([^"]+)"/);
console.log(m ? m[1] : c.replace(/ (hook|reset).*$/, ""));
' "$cmd")"
norm="$(node -p 'process.argv[1].split(String.fromCharCode(92)).join("/")' "$registered")"
case "$norm" in *node_modules*|*_npx*) fail "hook points into node_modules or the npx cache: $registered" ;; esac
[ -f "$registered" ] || fail "registered binary does not exist: $registered"
"$registered" version >/dev/null || fail "registered binary does not run: $registered version"
echo "npx test ok"
