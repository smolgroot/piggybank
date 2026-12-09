#!/bin/sh
# Tests scripts/check-docs.sh: it passes on the real tree and fails on a fixture that breaks each rule.
set -eu
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

sh scripts/check-docs.sh . >/dev/null || { echo "real tree should pass" >&2; exit 1; }

# A minimal passing tree; each case copies it and breaks one rule.
good="$tmp/good"
mkdir -p "$good/docs/demo" "$good/docs/public" "$good/docs/.vitepress/theme"
printf '# x\n\n## Language\n\n**Marker**:\nA pointer.\n\n**Run**:\nA block.\n' > "$good/GLOSSARY.md"
printf 'Set Theme { "name": "piggy" }\nHide\nType "export PIGGY_HOME=$(mktemp -d)"\nShow\n' > "$good/docs/demo/theme.tape"
printf 'Output docs/demo/a.gif\nSource docs/demo/theme.tape\n' > "$good/docs/demo/a.tape"
printf 'GIF89a' > "$good/docs/demo/a.gif"
printf 'GIF89a' > "$good/docs/public/b.gif"
printf -- '---\nlayout: home\nfeatures:\n  - title: A\n    link: /page\n---\nYour AI pays once.\n<div class="pixel-frame"><img src="/b.gif"></div>\n' > "$good/docs/index.md"
printf '![a](./demo/a.gif)\n' > "$good/docs/page.md"
printf '.a { border-radius: 0; }\n.b { border-radius: 0px 0 0 0; }\n' > "$good/docs/.vitepress/theme/style.css"
sh scripts/check-docs.sh "$good" >/dev/null || { echo "good fixture should pass" >&2; exit 1; }

expect_fail() {
  name="$1"
  if sh scripts/check-docs.sh "$tmp/$name" >/dev/null 2>&1; then echo "$name should fail" >&2; exit 1; fi
}
case_of() { rm -rf "${tmp:?}/$1"; cp -R "$good" "$tmp/$1"; }
# Portable in-place edit (BSD and GNU sed disagree on -i): edit FILE SCRIPT
edit() { sed "$2" "$1" > "$1.new" && mv "$1.new" "$1"; }

case_of tape-without-gif; rm "$tmp/tape-without-gif/docs/demo/a.gif"; expect_fail tape-without-gif
case_of missing-gif; printf '![x](/nope.gif)\n' >> "$tmp/missing-gif/docs/page.md"; expect_fail missing-gif
case_of missing-png; printf '![x](/shots/nope.png)\n' >> "$tmp/missing-png/docs/page.md"; expect_fail missing-png
case_of rounded; printf '.c { border-radius: 4px; }\n' >> "$tmp/rounded/docs/.vitepress/theme/style.css"; expect_fail rounded
case_of remote-font; printf '@import url("https://fonts.googleapis.com/css2?family=Silkscreen");\n' >> "$tmp/remote-font/docs/.vitepress/theme/style.css"; expect_fail remote-font
case_of missing-font; printf '@font-face { src: url("/fonts/nope.woff2"); }\n' >> "$tmp/missing-font/docs/.vitepress/theme/style.css"; expect_fail missing-font
case_of jargon; printf 'Each repeat becomes a marker.\n' >> "$tmp/jargon/docs/index.md"; expect_fail jargon
case_of own-theme; printf 'Set Theme "Dracula"\n' >> "$tmp/own-theme/docs/demo/a.tape"; expect_fail own-theme
case_of no-theme; edit "$tmp/no-theme/docs/demo/a.tape" '/^Source/d'; expect_fail no-theme
case_of real-home; edit "$tmp/real-home/docs/demo/theme.tape" '/PIGGY_HOME/d'; expect_fail real-home
case_of dead-card; edit "$tmp/dead-card/docs/index.md" 's|link: /page|link: /nope|'; expect_fail dead-card
case_of no-frame; edit "$tmp/no-frame/docs/index.md" 's|pixel-frame|plain|'; expect_fail no-frame
case_of own-home; printf 'Type "export PIGGY_HOME=$HOME/.piggybank"\n' >> "$tmp/own-home/docs/demo/a.tape"; expect_fail own-home
case_of orphan-gif; printf "# x\n" > "$tmp/orphan-gif/docs/page.md"; expect_fail orphan-gif
echo ok
