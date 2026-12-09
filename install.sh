#!/bin/sh
# piggybank installer:  curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh
# Env: PIGGY_VERSION (default latest)  PIGGY_BIN_DIR (default ~/.local/bin)
#      PIGGY_INIT=claude|copilot|all|auto (default auto)  PIGGY_NO_INIT=1 to skip hook setup
set -eu

REPO="${PIGGY_REPO:-smolgroot/piggybank}"
VERSION="${PIGGY_VERSION:-latest}"
BIN_DIR="${PIGGY_BIN_DIR:-$HOME/.local/bin}"

say() { printf 'piggybank: %s\n' "$*"; }
die() { say "$*" >&2; exit 1; }

case "$(uname -s)" in
  Linux)  os=unknown-linux-musl ;;
  Darwin) os=apple-darwin ;;
  *) die "unsupported OS $(uname -s). On Windows: download piggybank-x86_64-pc-windows-msvc.zip from the releases page." ;;
esac
case "$(uname -m)" in
  x86_64|amd64)  arch=x86_64 ;;
  arm64|aarch64) arch=aarch64 ;;
  *) die "unsupported CPU $(uname -m)" ;;
esac
target="$arch-$os"
asset="piggybank-$target.tar.gz"
if [ -n "${PIGGY_BASE_URL:-}" ]; then
  base="$PIGGY_BASE_URL"
elif [ "$VERSION" = latest ]; then
  base="https://github.com/$REPO/releases/latest/download"
else
  base="https://github.com/$REPO/releases/download/$VERSION"
fi

if command -v curl >/dev/null 2>&1; then fetch() { curl -fsSL "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then fetch() { wget -qO "$2" "$1"; }
else die "need curl or wget"; fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading $asset ($VERSION)"
fetch "$base/$asset" "$tmp/$asset" || die "download failed: $base/$asset"

sum="piggybank-$target.sha256"
fetch "$base/$sum" "$tmp/sum" || die "download failed: $base/$sum"
want="$(cut -d' ' -f1 < "$tmp/sum")"
if command -v sha256sum >/dev/null 2>&1; then got="$(sha256sum "$tmp/$asset" | cut -d' ' -f1)"
else got="$(shasum -a 256 "$tmp/$asset" | cut -d' ' -f1)"; fi
[ "$want" = "$got" ] || die "checksum mismatch for $asset"
say "checksum ok"

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$BIN_DIR"
install -m 755 "$tmp/piggybank" "$BIN_DIR/piggybank" 2>/dev/null || { cp "$tmp/piggybank" "$BIN_DIR/piggybank"; chmod 755 "$BIN_DIR/piggybank"; }
say "installed $BIN_DIR/piggybank ($("$BIN_DIR/piggybank" version))"

if [ "${PIGGY_NO_INIT:-0}" != 1 ]; then
  "$BIN_DIR/piggybank" init "${PIGGY_INIT:-auto}"
fi

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) say "add $BIN_DIR to your PATH so the agent can run \`piggybank show\`" ;;
esac
