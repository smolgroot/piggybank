# Render with: vhs docs/demo/shots.tape   (from the repo root; piggybank on PATH)
# Writes the PNG screenshots the docs pages use to docs/public/shots/. State goes to a throwaway PIGGY_HOME.
# shots.gif is a by-product VHS insists on; it is gitignored.
Output docs/demo/shots.gif

Set Shell "bash"
Set FontSize 18
Set Width 1200
Set Height 420
Set Padding 20
Set Theme "Catppuccin Mocha"
Set TypingSpeed 20ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && clear" Enter
Show

# how-it-works: a repeat becomes a Marker
Type "sh docs/demo/fixture.sh | piggybank filter > /dev/null" Enter
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 1500ms
Screenshot docs/public/shots/marker.png

# lossless: show returns the Original
Hide
Type "clear" Enter
Show
Type "piggybank show $(sh docs/demo/fixture.sh | piggybank filter | grep -o 'oink#[0-9a-f]*' | cut -d# -f2)" Enter
Sleep 1500ms
Screenshot docs/public/shots/show.png

# stats
Hide
Type "clear" Enter
Show
Type "piggybank stats" Enter
Sleep 1s
Screenshot docs/public/shots/stats.png

# bill, on a small sample transcript
Hide
Type "clear" Enter
Show
Type "piggybank bill docs/demo/transcript.jsonl" Enter
Sleep 1500ms
Screenshot docs/public/shots/bill.png

# init, in a throwaway project directory
Hide
Type "clear && cd $(mktemp -d)" Enter
Show
Type "piggybank init claude --project" Enter
Sleep 1500ms
Screenshot docs/public/shots/init.png
