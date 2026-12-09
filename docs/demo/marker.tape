# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/marker.gif. 
Output docs/public/marker.gif

Set Height 600
Set TypingSpeed 15ms
Source docs/demo/theme.tape

Type "# First run: the Original passes through untouched" Enter
Sleep 200ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 2500ms

Type "clear" Enter
Type "# Same output again: it becomes one Marker" Enter
Sleep 200ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 4s
