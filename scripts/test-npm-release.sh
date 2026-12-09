#!/bin/sh
# Runs scripts/npm-release.sh --dry-run against a fake release, then checks that tampering and version mismatch fail.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM
fail() { echo "npm release test failed: $*" >&2; exit 1; }
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
export HOME="$work/home" npm_config_cache="$work/cache" npm_config_update_notifier=false
mkdir -p "$work/home" "$work/stub" "$work/rel"

echo stub > "$work/stub/piggybank"
echo stub > "$work/stub/piggybank.exe"
for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
  tar -czf "$work/rel/piggybank-$t.tar.gz" -C "$work/stub" piggybank
  echo "$(sha "$work/rel/piggybank-$t.tar.gz")  piggybank-$t.tar.gz" > "$work/rel/piggybank-$t.sha256"
done
t=x86_64-pc-windows-msvc
(cd "$work/stub" && zip -q "$work/rel/piggybank-$t.zip" piggybank.exe) || fail "zip not available"
echo "$(sha "$work/rel/piggybank-$t.zip")  piggybank-$t.zip" > "$work/rel/piggybank-$t.sha256"

ver="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)"
out="$(sh "$here/scripts/npm-release.sh" "v$ver" "$work/rel" --dry-run 2>&1)" || fail "dry run failed: $out"
[ "$(printf '%s\n' "$out" | grep -c '^dry run: ')" = 6 ] || fail "expected 6 dry-run publishes: $out"
printf '%s\n' "$out" | grep '^dry run: ' | tail -n 1 | grep -q '^dry run: @smolgroot/piggybank@' || fail "main package not last: $out"

sh "$here/scripts/npm-release.sh" v9.9.9 "$work/rel" --dry-run >/dev/null 2>&1 && fail "version mismatch passed"
echo tampered >> "$work/rel/piggybank-x86_64-apple-darwin.tar.gz"
out="$(sh "$here/scripts/npm-release.sh" "v$ver" "$work/rel" --dry-run 2>&1)" && fail "tampered checksum passed"
case "$out" in *dry\ run:*) fail "published before checksum failure" ;; esac
echo "npm release test ok"
