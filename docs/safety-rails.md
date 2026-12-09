# Safety rails

- Never changes Edit, Write, NotebookEdit, AskUserQuestion, ExitPlanMode or Todo output.
- In Claude Code the hook runs for every tool so each call is logged, but only output of Bash, Read, Grep, Glob, WebFetch, WebSearch, Task, Agent and MCP tools can change, and only in text fields (`stdout`, `stderr`, `content`, `output`, `result`, `text`, `file`). If you installed an earlier build, rerun `piggybank init`.
- Lists in other fields are not rewritten, so repeated Glob and Grep file lists (`filenames`) and WebSearch results (`results`) are **not** deduplicated.
- File reads (`Read`, `view`, `*read_file`) are never cleaned or partly elided; only **Whole-output dedup** applies, because exact-match edits need the real lines.
- Outputs under 256 bytes are left alone, because a **Marker** would cost more than it saves.
- The hook fails open and every elided **Original** stays recoverable; see [Lossless](./lossless).
