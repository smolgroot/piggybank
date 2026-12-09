#!/bin/sh
# Packs the host's platform package and the main package, installs both tarballs into a temp prefix, and checks the launcher.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM
fail() { echo "npm test failed: $*" >&2; exit 1; }

plat="$(node -p 'process.platform + "-" + process.arch')"
pkgdir="$here/npm/platforms/$plat"
[ -d "$pkgdir" ] || fail "no platform package source for $plat"
exe=piggybank
[ "$(node -p process.platform)" = win32 ] && exe=piggybank.exe

# Build the host platform package in a copy, with a stub binary standing in for the release binary.
stage="$work/stage"
mkdir -p "$stage"
cp -R "$here/npm/piggybank" "$stage/main"
cp -R "$pkgdir" "$stage/plat"
if [ "$exe" = piggybank.exe ]; then
  # Windows cannot run a shell-script stub as .exe, so use the real binary and compare the launcher against it directly.
  real="$here/target/release/piggybank.exe"
  [ -f "$real" ] || fail "build the release binary first: $real"
  cp "$real" "$stage/plat/$exe"
else
  # shellcheck disable=SC2016
  printf '#!/bin/sh\nif [ "$1" = version ]; then echo "piggybank 0.0.0-test"; exit 0; fi\necho "args: $*"\nexit 7\n' > "$stage/plat/$exe"
  chmod 755 "$stage/plat/$exe"
fi

mkdir -p "$work/tgz" "$work/prefix" "$work/home"
export HOME="$work/home" npm_config_cache="$work/cache" npm_config_update_notifier=false
(cd "$stage/plat" && npm pack --pack-destination "$work/tgz" >/dev/null 2>&1) || fail "npm pack of platform package"
(cd "$stage/main" && npm pack --pack-destination "$work/tgz" >/dev/null 2>&1) || fail "npm pack of main package"
(cd "$work/prefix" && npm init -y >/dev/null 2>&1 && npm install --no-audit --no-fund "$work"/tgz/*.tgz >/dev/null 2>&1) || fail "npm install of tarballs"

launcher="$work/prefix/node_modules/.bin/piggybank"
if [ "$exe" = piggybank.exe ]; then
  want="$("$stage/plat/$exe" version)"
  out="$("$launcher" version)" || fail "version exited non-zero"
  [ "$out" = "$want" ] || fail "version printed: $out, wanted: $want"
  rc=0; want_rc=0
  "$stage/plat/$exe" show nonexistent-id >/dev/null 2>&1 || want_rc=$?
  "$launcher" show nonexistent-id >/dev/null 2>&1 || rc=$?
  [ "$rc" = "$want_rc" ] || fail "exit code not passed through, got $rc, wanted $want_rc"
else
  out="$("$launcher" version)" || fail "version exited non-zero"
  [ "$out" = "piggybank 0.0.0-test" ] || fail "version printed: $out"

  rc=0
  out="$("$launcher" show abc --flag)" || rc=$?
  [ "$rc" = 7 ] || fail "exit code not passed through, got $rc"
  [ "$out" = "args: show abc --flag" ] || fail "arguments not passed through: $out"
fi

rm -rf "$work/prefix/node_modules/@smolgroot/piggybank-$plat"
rc=0
out="$("$launcher" version 2>&1)" || rc=$?
[ "$rc" != 0 ] || fail "launcher succeeded without platform package"
case "$out" in *"$plat"*install.sh*releases*|*"$plat"*releases*install.sh*) ;; *) fail "missing-package message: $out" ;; esac
echo "npm test ok"
