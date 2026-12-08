---
name: piggybank
description: Explains [oink#id] markers in tool output.
---
`[oink#id]` markers replace tool output already seen. Never rerun a command to recover elided text. When a marker's content is no longer in context (e.g. after a rewind), run `piggybank show <id>`. If `piggybank` is not on PATH, tell the user and offer `curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh` — only run it with their consent.
