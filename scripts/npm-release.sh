#!/bin/sh
# Assembles the six npm packages from a GitHub release's assets and publishes them, platform packages first.
# Usage: scripts/npm-release.sh <tag> <assets-dir> [--dry-run]
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
tag="${1:?usage: npm-release.sh <tag> <assets-dir> [--dry-run]}"
assets="${2:?usage: npm-release.sh <tag> <assets-dir> [--dry-run]}"
dry="${3:-}"
fail() { echo "npm release failed: $*" >&2; exit 1; }
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

version="${tag#v}"
# CARGO_TOML lets the dry-run workflow check a tag's Cargo.toml while running this tree's script.
cargo_version="$(sed -n 's/^version = "\(.*\)"/\1/p' "${CARGO_TOML:-$here/Cargo.toml}" | head -n 1)"
[ "$version" = "$cargo_version" ] || fail "tag $tag does not match Cargo version $cargo_version"

# The first npm release goes to next for a manual check; every later release is latest.
# Delete this special case once 0.1.2 is promoted to latest.
if [ "$version" = "0.1.2" ]; then disttag=next; else disttag=latest; fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM
cp -R "$here/npm" "$work/npm"

# Verify every checksum and unpack every binary before anything is published.
for entry in x86_64-unknown-linux-musl:linux-x64:tar.gz:piggybank aarch64-unknown-linux-musl:linux-arm64:tar.gz:piggybank \
  x86_64-apple-darwin:darwin-x64:tar.gz:piggybank aarch64-apple-darwin:darwin-arm64:tar.gz:piggybank \
  x86_64-pc-windows-msvc:win32-x64:zip:piggybank.exe; do
  IFS=: read -r target plat ext exe <<EOF2
$entry
EOF2
  archive="$assets/piggybank-$target.$ext"
  [ -f "$archive" ] || fail "missing $archive"
  [ -f "$assets/piggybank-$target.sha256" ] || fail "missing checksum for $target"
  want="$(cut -d' ' -f1 < "$assets/piggybank-$target.sha256")"
  [ "$(sha "$archive")" = "$want" ] || fail "checksum mismatch for piggybank-$target.$ext"
  dest="$work/npm/platforms/$plat"
  if [ "$ext" = zip ]; then unzip -oq "$archive" "$exe" -d "$dest"; else tar -xzf "$archive" -C "$dest" "$exe"; fi
  [ -f "$dest/$exe" ] || fail "$exe not found in $archive"
  chmod 755 "$dest/$exe"
done

# Set every package version from the tag, including the main package's optionalDependencies.
for pj in "$work"/npm/platforms/*/package.json "$work/npm/piggybank/package.json"; do
  VERSION="$version" PJ="$pj" node -e '
    const fs = require("fs"), p = JSON.parse(fs.readFileSync(process.env.PJ, "utf8"));
    p.version = process.env.VERSION;
    for (const k of Object.keys(p.optionalDependencies || {})) p.optionalDependencies[k] = process.env.VERSION;
    fs.writeFileSync(process.env.PJ, JSON.stringify(p, null, 2) + "\n");'
done

publish() {
  dir="$1"
  name="$(cd "$dir" && node -p "require('./package.json').name")"
  if [ "$dry" = --dry-run ]; then
    echo "dry run: $name@$version ($disttag)"
    (cd "$dir" && npm publish --dry-run --access public --tag "$disttag") || fail "dry-run publish of $name"
  elif npm view "$name@$version" version >/dev/null 2>&1; then
    echo "NOTICE: $name@$version is already published; skipping it (a rerun after a partial release). Check that every package is published: npm view <name>@$version" >&2
  else
    (cd "$dir" && npm publish --provenance --access public --tag "$disttag") || fail "publish of $name"
  fi
}

for p in linux-x64 linux-arm64 darwin-x64 darwin-arm64 win32-x64; do publish "$work/npm/platforms/$p"; done
publish "$work/npm/piggybank"
