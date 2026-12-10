# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/demo.gif. 
Output docs/public/demo.gif

Set Height 840
Set TypingSpeed 35ms
Source docs/demo/theme.tape

Type "# First run: the output passes through untouched" Enter
Sleep 700ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 4s

Type "clear" Enter
Type "# Same output again: one [oink#...] Marker" Enter
Sleep 700ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 4s

Hide
# The id comes from a throwaway state dir so it doesn't add calls to the stats shown below.
Type "ID=$(export PIGGY_HOME=$(mktemp -d); for i in 1 2; do sh docs/demo/fixture.sh | piggybank filter; done | grep -o 'oink#[0-9a-f]*' | head -1 | cut -d# -f2) && clear" Enter
Show

Type "# The Original comes back byte for byte" Enter
Type "piggybank show $ID" Enter
Sleep 4s

Type "clear" Enter
Type "piggybank stats" Enter
Sleep 4s
