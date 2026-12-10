# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/stats.gif.
Output docs/public/stats.gif

Set Height 504
Set TypingSpeed 25ms
Source docs/demo/theme.tape

Hide
Type "for i in 1 2; do sh docs/demo/fixture.sh | piggybank filter > /dev/null; done; clear" Enter
Show

Type "# What the hook has done so far" Enter
Sleep 300ms
Type "piggybank stats" Enter
Sleep 4s
