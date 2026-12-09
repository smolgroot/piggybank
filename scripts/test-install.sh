#!/bin/sh
# Runs install.sh against a local fake release: good checksum installs, bad or missing checksum refuses.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM

rel="$work/release"
mkdir -p "$rel" "$work/stub"
printf '#!/bin/sh\necho "piggybank 0.0.0-test"\n' > "$work/stub/piggybank"
chmod 755 "$work/stub/piggybank"
tar -czf "$work/asset.tar.gz" -C "$work/stub" piggybank

sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
  cp "$work/asset.tar.gz" "$rel/piggybank-$t.tar.gz"
  echo "$(sha "$work/asset.tar.gz")  piggybank-$t.tar.gz" > "$rel/piggybank-$t.sha256"
done

install_it() {
  PIGGY_BASE_URL="file://$rel" PIGGY_BIN_DIR="$work/bin" PIGGY_NO_INIT=1 sh "$here/install.sh" 2>&1
}
fail() { echo "install test failed: $*" >&2; exit 1; }

out="$(install_it)" || fail "good release did not install: $out"
case "$out" in *"checksum ok"*) ;; *) fail "no 'checksum ok' in: $out" ;; esac

for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
  echo "0000  piggybank-$t.tar.gz" > "$rel/piggybank-$t.sha256"
done
out="$(install_it)" && fail "tampered checksum was accepted"
case "$out" in *"checksum mismatch"*) ;; *) fail "expected 'checksum mismatch', got: $out" ;; esac

rm -f "$rel"/*.sha256
out="$(install_it)" && fail "missing checksum was accepted"
case "$out" in *"download failed"*) ;; *) fail "expected 'download failed', got: $out" ;; esac
echo "install test ok"
