#!/bin/sh
# Re-renders every VHS tape under docs/ into its committed GIF. Local only; CI doesn't run VHS.
# Needs vhs and piggybank on PATH. Usage: scripts/render-gifs.sh
set -eu
cd "$(dirname "$0")/.."
command -v vhs >/dev/null || { echo "vhs is not installed: https://github.com/charmbracelet/vhs" >&2; exit 1; }
command -v piggybank >/dev/null || { echo "piggybank is not on PATH (cargo build --release; add target/release)" >&2; exit 1; }
for tape in $(sh scripts/list-tapes.sh); do
  echo "rendering $tape"
  vhs "$tape"
done
