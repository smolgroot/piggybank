# Render with: scripts/render-gifs.sh   (renders every tape; needs vhs and piggybank on PATH)
# Writes docs/public/show.gif. 
Output docs/public/show.gif

Set Height 840
Set TypingSpeed 15ms
Source docs/demo/theme.tape

Hide
Type "sh docs/demo/fixture.sh | piggybank filter > /dev/null; ID=$(sh docs/demo/fixture.sh | piggybank filter | grep -o 'oink#[0-9a-f]*' | cut -d# -f2) && clear" Enter
Show

Type "# A repeat was replaced by a Marker" Enter
Sleep 200ms
Type "sh docs/demo/fixture.sh | piggybank filter" Enter
Sleep 2s

Type "clear" Enter
Type "# Ask for the Original: it comes back byte for byte" Enter
Sleep 200ms
Type "piggybank show $ID" Enter
Sleep 4s
