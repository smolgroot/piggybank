# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/init.gif. Runs in a throwaway project dir with a throwaway PIGGY_HOME.
Output docs/public/init.gif

Source docs/demo/theme.tape

Set Width 1200
Set Height 500
Set TypingSpeed 25ms

Hide
Type "export PIGGY_HOME=$(mktemp -d) PS1='$ ' && cd $(mktemp -d) && clear" Enter
Show

Type "# Hook piggybank into Claude Code for this project" Enter
Sleep 300ms
Type "piggybank init claude --project" Enter
Sleep 3s

Type "clear" Enter
Type "# Undo it just as easily" Enter
Sleep 300ms
Type "piggybank init claude --project --remove" Enter
Sleep 3s
