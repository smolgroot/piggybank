# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/marker.gif. State goes to a throwaway PIGGY_HOME, never your real one.
Output docs/public/marker.gif

Source docs/demo/theme.tape

Set Width 1200
Set Height 600
Set TypingSpeed 15ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && clear" Enter
Show

Type "# First run: the Original passes through untouched" Enter
Sleep 200ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 2500ms

Type "clear" Enter
Type "# Same output again: it becomes one Marker" Enter
Sleep 200ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 4s
