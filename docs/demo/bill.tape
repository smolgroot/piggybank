# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/bill.gif from the small sample transcript. State goes to a throwaway PIGGY_HOME.
Output docs/public/bill.gif

Source docs/demo/theme.tape

Set Width 1200
Set Height 520
Set TypingSpeed 25ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && clear" Enter
Show

Type "# What did this conversation cost?" Enter
Sleep 300ms
Type "piggybank bill docs/demo/transcript.jsonl" Enter
Sleep 5s
