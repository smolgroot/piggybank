# Render with: vhs docs/demo/demo.tape   (run from the repo root; needs piggybank on PATH)
# Writes docs/demo/demo.gif. State goes to a throwaway PIGGY_HOME, never your real one.
Output docs/demo/demo.gif

Set Shell "bash"
Set FontSize 18
Set Width 1200
Set Height 600
Set Padding 20
Set Theme "Catppuccin Mocha"
Set TypingSpeed 40ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && clear" Enter
Show

Type "# First run: the output passes through untouched" Enter
Sleep 500ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 4s

Type "clear" Enter
Type "# Same output again: one [oink#...] Marker" Enter
Sleep 500ms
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
