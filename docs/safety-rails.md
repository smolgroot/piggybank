# Safety rails

piggybank leaves alone anything your agent needs exactly as it is: the results of its own edits, files it reads to edit them, and output too small to be worth shortening.

## What is never changed

piggybank only replaces text with a **Marker** where the **Original** is safe to stand in for. Every elided Original stays recoverable, and the hook fails open; see [Lossless](./lossless).

- Never changes Edit, Write, NotebookEdit, AskUserQuestion, ExitPlanMode or Todo output.
- File reads (`Read`, `view`, `*read_file`) are never cleaned or partly elided; only **Whole-output dedup** applies, because exact-match edits need the real lines.
- Outputs under 256 bytes are left alone, because a Marker would cost more than it saves.

## Which tools and fields can change

- In Claude Code the hook runs for every tool so each call is logged, but only output of Bash, Read, Grep, Glob, WebFetch, WebSearch, Task, Agent and MCP tools can change, and only in text fields (`stdout`, `stderr`, `content`, `output`, `result`, `text`, `file`). If you installed an earlier build, rerun `piggybank init`.
- Lists in other fields are not rewritten, so repeated Glob and Grep file lists (`filenames`) and WebSearch results (`results`) are **not** deduplicated.
