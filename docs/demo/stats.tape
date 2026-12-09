# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/stats.gif. State goes to a throwaway PIGGY_HOME.
Output docs/public/stats.gif

Source docs/demo/theme.tape

Set Width 1200
Set Height 360
Set TypingSpeed 25ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && for i in 1 2; do sh docs/demo/fixture.sh | piggybank filter > /dev/null; done; clear" Enter
Show

Type "# What the hook has done so far" Enter
Sleep 300ms
Type "piggybank stats" Enter
Sleep 4s
