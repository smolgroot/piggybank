# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/bill.gif from the small sample transcript.
Output docs/public/bill.gif

Set Height 900
Set TypingSpeed 25ms
Source docs/demo/theme.tape

Type "# What did this conversation cost?" Enter
Sleep 300ms
Type "piggybank bill docs/demo/transcript.jsonl" Enter
Sleep 5s
