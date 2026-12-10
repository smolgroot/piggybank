# What every tape shares: the piggy terminal theme, the frame, and a hidden preamble that points PIGGY_HOME at a
# throwaway dir, forces color and truecolor (so piggybank shows its banner and brand colors although VHS records
# through a pipe), and sets a plain prompt. Colors come from the logo (docs/public/piggybank-animated.svg): cream text,
# pink and gold accents, on a darker shade of the logo's brown for contrast.
# A tape sets its Height and TypingSpeed, then pulls this in with: Source docs/demo/theme.tape
Set Theme { "name": "piggy", "background": "#2e1a06", "foreground": "#fff4c4", "cursor": "#ee5f86", "selection": "#7a4710", "black": "#1f1104", "red": "#ee5f86", "green": "#fff1a6", "yellow": "#ffc93c", "blue": "#f28aa6", "magenta": "#ee5f86", "cyan": "#ffc93c", "white": "#fff4c4", "brightBlack": "#a87a45", "brightRed": "#f28aa6", "brightGreen": "#fff1a6", "brightYellow": "#ffc93c", "brightBlue": "#f28aa6", "brightMagenta": "#f28aa6", "brightCyan": "#ffc93c", "brightWhite": "#ffffff" }
Set FontFamily "JetBrains Mono"
Set FontSize 26
Set Padding 20
Set Width 1400
Set Shell "bash"

Hide
Type "export PIGGY_HOME=$(mktemp -d) CLICOLOR_FORCE=1 COLORTERM=truecolor PS1='$ ' && clear" Enter
Show
