#!/bin/sh
# Lists the VHS tapes that render a GIF: every tape under docs/ but the shared docs/demo/theme.tape.
# Usage: scripts/list-tapes.sh [repo root]
set -eu
cd "${1:-$(dirname "$0")/..}"
find docs -name '*.tape' -not -path '*/node_modules/*' -not -path docs/demo/theme.tape | sort
