#!/bin/sh
# Tests scripts/check-readme.sh: it passes on the real README and fails on a drifted one.
set -eu
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

sh scripts/check-readme.sh README.md >/dev/null || { echo "real README should pass" >&2; exit 1; }

sed 's#main/install.sh#dev/install.sh#' README.md > "$tmp/install"
if sh scripts/check-readme.sh "$tmp/install" >/dev/null 2>&1; then echo "drifted install line should fail" >&2; exit 1; fi

sed 's#smolgroot.github.io/piggybank/#example.com/#' README.md > "$tmp/docs"
if sh scripts/check-readme.sh "$tmp/docs" >/dev/null 2>&1; then echo "drifted docs link should fail" >&2; exit 1; fi
echo ok
