# piggybank

**Stop paying twice for the same tool output.**

Agents re-run `cargo test`, re-read the same file and re-grep the same tree. Each copy goes
back into the context and gets billed again on **every later turn**. `piggybank` is a ~650 KB Rust
binary that sits on the PostToolUse hook and swaps a repeat for a one-line pointer:

```
[oink#3fa91c02d1: identical to earlier output of Bash `cargo test`, already in context. Full text: `piggybank show 3fa91c02d1`]
```

```sh
curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh
```

That one command installs the binary, finds Claude Code and/or Copilot CLI, wires the hooks and
drops a 55-token skill so the model knows what the markers mean. Restart your agent and you're set.

## What it does, per tool output

1. Strips ANSI codes and `\r` progress-bar redraws
2. Collapses identical consecutive lines (`[oink: line above repeated 412 more times]`)
3. **Whole-output dedup**: identical to anything earlier in this session → one-line marker
4. **Run dedup**: ≥ 8 lines that appear together, in the same order, in one earlier output this session → one-line marker naming that output; `show` returns exactly the elided lines
   (re-running a test suite with one new failure keeps only the new part)

It is **lossless**: every elided byte is stored locally, so `piggybank show <id>` gives it back. It never
summarizes, never guesses, and has no per-command filters that can drop the line you needed.
It **fails open**: bad input, unknown harness or any error means no output, so your agent sees the
original result.

## Harnesses

| Harness | How | Replace mechanism |
|---|---|---|
| Claude Code | `PostToolUse` in `~/.claude/settings.json` | `hookSpecificOutput.updatedToolOutput` (same shape as the tool's own output) |
| GitHub Copilot CLI / cloud agent | `postToolUse` in `~/.copilot/hooks/piggybank.json` or `.github/hooks/` | `modifiedResult.textResultForLlm` |
| VS Code-style PascalCase hooks | same payload as Claude | same as Claude |
| Anything else (Codex, Gemini, OpenCode plugins, scripts) | `cmd \| piggybank filter --session $ID --label "cmd"` | stdout |

`piggybank init claude|copilot|all [--project] [--remove]` sets up one harness by hand.
`--project` writes to `.claude/` / `.github/hooks/` so the whole team gets it.

Claude Code also gets a `PreCompact` hook that runs `piggybank reset --hook`. After compaction the
originals are gone from the context, so piggybank forgets them and never points at nothing.

## Safety rails

- Never touches Edit/Write/NotebookEdit/AskUserQuestion/ExitPlanMode/Todo output
- In Claude Code the hook runs for every tool so each call is logged, but only Bash, Read, Grep, Glob, WebFetch, WebSearch, Task, Agent and MCP output can change. If you installed an earlier build, rerun `piggybank init`
- File reads (`Read`, `view`, `*read_file`) are never cleaned or partly elided; only whole-output dedup applies, because exact-match edits need the real lines
- Outputs under 256 bytes are left alone, because a marker would cost more than it saves
- State is per session, so two sessions never dedup against each other

## Config (env)

| Var | Default | |
|---|---|---|
| `PIGGY_OFF` | `0` | `1` disables the hook |
| `PIGGY_MIN_BYTES` | `256` | ignore smaller outputs |
| `PIGGY_RUN` | `8` | min repeated lines to elide |
| `PIGGY_IDLE_MIN` | `60` | forget a session after this idle gap (matches Claude Code clearing old results) |
| `PIGGY_HOME` | `~/.cache/piggybank` | state dir |

## `piggybank stats`

```
sessions        12
calls           1840
hits            311
bytes in/out    9800000 -> 6100000  (-37.8%)
```

This is hook activity, not a savings claim: bytes are not billed tokens.

## `piggybank bill`

Real token usage and cost from your Claude Code transcripts, subagents included. For each transcript
it also lists calls that succeeded but are missing from the hook log (`never ran`). Failed and denied
calls are left out, because Claude Code doesn't send them to `PostToolUse`.

## Why another one? Because the others can't show you the bill

Independent paired benchmarks of the most popular command rewriter (JetBrains, Quesma, 2026)
found **no net cost saving and sometimes higher cost**, even with "60-90% tokens saved" on its own
dashboard. Three reasons: savings counted as `bytes/4` instead of billed tokens, prompt caching
already makes repeated context cheap, and lossy compression adds turns (the model re-runs things to
get back what was cut).

piggybank is built around those failures:

| | piggybank | squeez | rtk / chop / lean-ctx | headroom | caveman |
|---|---|---|---|---|---|
| Where | PostToolUse | Pre+PostToolUse, SessionStart, MCP | PreToolUse command rewrite | API proxy | prompt/skill |
| Lossy? | **no** (dedup only) | yes (filters, truncation, summaries) | yes (per-command filters) | reversible | n/a (prose) |
| Get elided text back | `piggybank show id`, no rerun | rerun with `--no-squeez` | rerun | model retrieves | n/a |
| Touches system prompt / memory files | no | persona + memory files rewritten | instructions file | optional | yes |
| Context overhead | ~55-token skill | 2.4 KB protocol + persona | small | n/a | skill |
| Config | 6 env vars | ~40 keys | many filters | large | modes |

Use them together if you like: caveman trims what the model writes, piggybank trims what it re-reads.

## Build

```sh
cargo build --release   # target/release/piggybank
cargo test
git tag v0.1.0 && git push --tags   # CI builds 5 targets + sha256 and publishes the release
```

MIT OR Apache-2.0
