#!/bin/sh
# Docs rules: every VHS tape has its GIF and a page showing it, every referenced GIF or PNG exists, theme assets are self-hosted,
# the landing page uses no glossary term, its card links resolve, and its GIF is pixel-framed.
# Usage: scripts/check-docs.sh [repo root]
set -eu
root="${1:-$(dirname "$0")/..}"
tapes="$(sh "$(dirname "$0")/list-tapes.sh" "$root")"
cd "$root"
fail=0
err() { echo "$*" >&2; fail=1; }

# A tape's Output GIF must be committed.
# Loops read from heredocs, not pipes, so err() runs in this shell and keeps $fail.
for tape in $tapes; do
  while IFS= read -r out; do
    [ -n "$out" ] || continue
    [ -f "$out" ] || err "$tape: its GIF $out is not committed"
    grep -rqF --include='*.md' --exclude-dir=node_modules "$(basename "$out")" docs || err "$tape: no page shows its GIF $out"
  done <<EOF
$(sed -n 's/^Output[[:space:]]\{1,\}\([^[:space:]]*\.gif\).*/\1/p' "$tape")
EOF
done

# The shared docs/demo/theme.tape points PIGGY_HOME at a throwaway dir. Every other tape sources it,
# sets no theme of its own, and never points PIGGY_HOME anywhere but a throwaway dir.
# shellcheck disable=SC2016 # the $( ) is text to match, not to expand
grep -q 'PIGGY_HOME=\$(mktemp -d)' docs/demo/theme.tape || err "docs/demo/theme.tape: does not use a throwaway PIGGY_HOME"
for tape in $tapes; do
  grep -q '^Source[[:space:]]\{1,\}docs/demo/theme.tape' "$tape" || err "$tape: does not Source docs/demo/theme.tape"
  ! grep -q '^Set[[:space:]]\{1,\}Theme' "$tape" || err "$tape: sets its own Theme; use docs/demo/theme.tape"
  # shellcheck disable=SC2016 # the $( ) is text to match, not to expand
  ! grep 'PIGGY_HOME=' "$tape" | grep -qv 'PIGGY_HOME=\$(mktemp -d)' || err "$tape: points PIGGY_HOME at a real dir"
done

# A GIF or PNG a page links to must exist: /x.gif is under docs/public, anything else is relative to the page.
while IFS= read -r page; do
  [ -n "$page" ] || continue
  dir="$(dirname "$page")"
  while IFS= read -r ref; do
    case "$ref" in
      '') continue ;;
      http*) continue ;;
      /*) path="docs/public$ref" ;;
      *) path="$dir/$ref" ;;
    esac
    [ -f "$path" ] || err "$page: references missing image $ref"
  done <<EOF
$(grep -oE '[^]("'"'"'[:space:]=]*\.(gif|png)' "$page" | sort -u)
EOF
done <<EOF
$(find docs README.md -name '*.md' -not -path '*/node_modules/*' 2>/dev/null)
EOF

if [ -d docs/.vitepress/theme ]; then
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
while IFS= read -r link; do
  [ -n "$link" ] || continue
  [ -f "docs${link%/}.md" ] || [ -f "docs${link%/}/index.md" ] || err "docs/index.md: link $link has no page"
done <<EOF
$(sed -n 's/^[[:space:]]*link:[[:space:]]*\(\/[^[:space:]#]*\).*/\1/p' docs/index.md)
EOF
grep -q 'class="pixel-frame"' docs/index.md || err "docs/index.md: no GIF in a pixel-frame"

exit "$fail"
