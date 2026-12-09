#!/bin/sh
# The README's install line must match the one in install.sh's header, and it must link the docs site.
# Usage: scripts/check-readme.sh [README path]
set -eu
cd "$(dirname "$0")/.."
readme="${1:-README.md}"
docs_url="https://smolgroot.github.io/piggybank/"

install_line="$(sed -n '2s/^#[^:]*:[[:space:]]*//p' install.sh)"
case "$install_line" in
  "curl "*" | sh") ;;
  *) echo "install.sh line 2 is not a 'curl ... | sh' command: $install_line" >&2; exit 1 ;;
esac

grep -qxF "$install_line" "$readme" || { echo "README is missing the install line from install.sh: $install_line" >&2; exit 1; }
grep -qF "]($docs_url)" "$readme" || { echo "README does not link the docs site: $docs_url" >&2; exit 1; }
