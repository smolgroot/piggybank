#!/bin/sh
# Docs rules: every VHS tape has its GIF and a page showing it, every referenced GIF exists, theme corners stay square,
# the landing page uses no glossary term, its card links resolve, and its GIF is pixel-framed.
# Usage: scripts/check-docs.sh [repo root]
set -eu
root="${1:-$(dirname "$0")/..}"
cd "$root"
fail=0
err() { echo "$*" >&2; fail=1; }

# A tape's Output GIF must be committed, unless it is a gitignored by-product.
for tape in $(find docs -name '*.tape' -not -path '*/node_modules/*'); do
  for out in $(sed -n 's/^Output[[:space:]]\{1,\}\([^[:space:]]*\.gif\).*/\1/p' "$tape"); do
    git check-ignore -q "$out" 2>/dev/null && continue
    [ -f "$out" ] || err "$tape: its GIF $out is not committed"
    grep -rqF --include='*.md' --exclude-dir=node_modules "$(basename "$out")" docs || err "$tape: no page shows its GIF $out"
  done
done

# Every tape but the shared theme sources docs/demo/theme.tape, sets no theme of its own,
# and keeps its state in a throwaway PIGGY_HOME.
for tape in $(find docs -name '*.tape' -not -path '*/node_modules/*' -not -path docs/demo/theme.tape); do
  grep -q '^Source[[:space:]]\{1,\}docs/demo/theme.tape' "$tape" || err "$tape: does not Source docs/demo/theme.tape"
  ! grep -q '^Set[[:space:]]\{1,\}Theme' "$tape" || err "$tape: sets its own Theme; use docs/demo/theme.tape"
  grep -q 'PIGGY_HOME=\$(mktemp -d)' "$tape" || err "$tape: does not use a throwaway PIGGY_HOME"
done

# A GIF a page links to must exist: /x.gif is under docs/public, anything else is relative to the page.
for page in $(find docs README.md -name '*.md' -not -path '*/node_modules/*' 2>/dev/null); do
  dir="$(dirname "$page")"
  for ref in $(grep -o '[^]("'"'"'[:space:]=]*\.gif' "$page" | sort -u); do
    case "$ref" in
      http*) continue ;;
      /*) path="docs/public$ref" ;;
      *) path="$dir/$ref" ;;
    esac
    [ -f "$path" ] || err "$page: references missing GIF $ref"
  done
done

# Theme stylesheets keep border-radius at 0.
if [ -d docs/.vitepress/theme ]; then
  bad="$(find docs/.vitepress/theme -name '*.css' -exec grep -Hn 'border-radius[[:space:]]*:' {} + \
    | grep -Ev 'border-radius[[:space:]]*:[[:space:]]*(0(px)?[[:space:]]*)+(!important)?[[:space:]]*(;|}|$)' || true)"
  [ -z "$bad" ] || err "theme sets a non-zero border-radius:
$bad"

  # Theme assets are self-hosted: no remote URL, and each url(/x) exists under docs/public.
  remote="$(find docs/.vitepress/theme -name '*.css' -exec grep -HnE 'url\([[:space:]]*["'"'"']?(https?:)?//' {} + || true)"
  [ -z "$remote" ] || err "theme loads a remote asset:
$remote"
  for ref in $(find docs/.vitepress/theme -name '*.css' -exec grep -ho 'url([[:space:]]*["'"'"']\{0,1\}/[^)"'"'"']*' {} + \
    | sed 's/^url([[:space:]]*["'"'"']\{0,1\}//' | sort -u); do
    [ -f "docs/public$ref" ] || err "theme references missing asset $ref"
  done
fi

# The landing page text uses none of the glossary terms (any case); link targets are not text.
text="$(sed 's/]([^)]*)/]/g; s/^\([[:space:]]*link:\).*/\1/' docs/index.md)"
terms="$(sed -n 's/^\*\*\([^*]*\)\*\*:.*/\1/p' GLOSSARY.md)"
jargon="$(echo "$terms" | while IFS= read -r term; do
  [ -z "$term" ] || echo "$text" | grep -inw -- "$term" | sed "s/^/\"$term\" at line /" || true
done)"
[ -z "$jargon" ] || err "docs/index.md uses glossary terms:
$jargon"

# Each landing-page card link is an existing page, and the demo GIF sits in a pixel frame.
for link in $(sed -n 's/^[[:space:]]*link:[[:space:]]*\(\/[^[:space:]#]*\).*/\1/p' docs/index.md); do
  [ -f "docs${link%/}.md" ] || [ -f "docs${link%/}/index.md" ] || err "docs/index.md: link $link has no page"
done
grep -q 'class="pixel-frame"' docs/index.md || err "docs/index.md: no GIF in a pixel-frame"

exit "$fail"
