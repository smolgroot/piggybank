# piggybank

**Stop paying twice for the same tool output.**

Agents re-run `cargo test`, re-read the same file and re-grep the same tree. Each copy goes
back into the context and is billed again on later turns. `piggybank` is a Rust binary (under
1 MB) that sits on the PostToolUse hook and swaps a repeat for a one-line **Marker**:

```
[oink#3fa91c02d1: identical to earlier output of Bash `cargo test`, already in context. Full text: `piggybank show 3fa91c02d1`]
```

```sh
curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh
```

On Linux and macOS (x86_64 and arm64) this downloads the latest release, checks its sha256, and
installs the binary to `~/.local/bin`. It then wires the hooks and a short skill into whichever of
`~/.claude` and `~/.copilot` it finds. Add `~/.local/bin` to your `PATH` if it isn't there, so the
agent can run `piggybank show`, and restart your agent. `PIGGY_VERSION`, `PIGGY_BIN_DIR`,
`PIGGY_INIT` and `PIGGY_NO_INIT=1` change what the installer does.

## What it does, per tool output

1. **Whole-output dedup**: identical to an earlier output in this **Session** → one Marker
2. **Run dedup**: a block of at least 8 substantive lines that appears contiguously and in the same
   order in one earlier output of this Session → one Marker naming that output. Only lines the model
   was shown unchanged there count, not ones that were elided, collapsed or cleaned. A line is
   substantive if it has 8 or more characters; shorter and blank lines may sit inside a Run but
   don't count. So a test rerun with one new failure keeps the new part
3. In the lines that stay: strips ANSI codes, `\r` progress-bar redraws, CRLF line endings and
   trailing spaces, and collapses 3 or more identical consecutive lines into one plus a Marker. If
   characters were stripped, a last-line Marker says so

If the result of 2 and 3, Markers included, is not shorter than the Original, the Original passes
through untouched. A repeat of an output that was shown shortened gets a Marker that says that,
not that the text is already in context.

Before a dedup Marker is written, the stored bytes are compared with the new output. A hash match
alone never hides anything.

## Lossless

**Lossless** means that `piggybank show <id>` returns every elided **Original** byte for byte
([ADR-0001](docs/adr/0001-lossless-means-original-bytes.md)). The Original is stored locally before
anything is changed. For a whole-output, repeated-line or cleanup Marker, `show` returns the whole
output; for a Run Marker, it returns exactly the elided lines.

`piggybank reset --all` deletes the stored Originals, after which old ids no longer resolve.

The hook **fails open**: bad input, an unknown payload or an error means no output, so your agent
sees the tool's own result.

## Sessions

Outputs are only deduplicated within one **Session**. The main agent and each Claude Code subagent
are separate Sessions, so a subagent is never pointed at output only its parent or a sibling saw.

A Session is forgotten:

- **On compaction.** Claude Code gets a `PreCompact` hook that runs `piggybank reset --hook`, which
  clears the main Session and its subagents.
- **After 60 idle minutes** (`PIGGY_IDLE_MIN`), counted from the last output of at least
  `PIGGY_MIN_BYTES`.

### The idle timer is a heuristic

Claude Code can drop old content from the context after a pause, but it is not a contract piggybank
can rely on (details and links in [#11](https://github.com/smolgroot/piggybank/issues/11)):

- Claude Code documents *idle compaction* (v2.1.290+) at about 54 idle minutes for conversations of
  200K tokens or more. It follows the 1-hour prompt-cache TTL of subscription plans; with an API
  key, Bedrock, Vertex or Foundry the default TTL is 5 minutes and it may not apply.
- Its docs mention clearing old tool results but give no timeout. A 60-minute figure comes only
  from unofficial, unverified reverse engineering.

If content is removed before piggybank forgets it, a Marker can point at text the model no longer
has. `piggybank show <id>` still returns it.

### Known limit: rewind

piggybank does not detect a conversation rewind (`/rewind`). This is **inferred from the Claude
Code docs and has not been observed**: a rewind keeps the same session id and fires no hook. If so,
piggybank still remembers output that the rewind removed, and a later repeat becomes a Marker
pointing at text the model can't see.

`piggybank show <id>` recovers it. To make piggybank forget, run
`piggybank reset --session <session id>`. A plain `piggybank reset` only clears the `default`
Session.

## Harnesses

| Harness | How | Replace mechanism |
|---|---|---|
| Claude Code | `PostToolUse` and `PreCompact` in `~/.claude/settings.json` | `hookSpecificOutput.updatedToolOutput` (same shape as the tool's own output) |
| GitHub Copilot CLI / cloud agent (**experimental**: not tested against a real session) | `postToolUse` in `~/.copilot/hooks/piggybank.json` or `.github/hooks/` | `modifiedResult.textResultForLlm` |
| Anything else that can pipe text | `cmd \| piggybank filter --session $ID --label "cmd"` | stdout |

`filter` only dedups UTF-8 text. Any other input is passed through byte for byte.

`piggybank init claude|copilot|all [--project] [--remove]` sets up a harness by hand. It is safe to
rerun and backs up a JSON file before changing it. `--project` writes to `.claude/` or `.github/` in
the current directory. The hook command holds the absolute path of your `piggybank` binary, so
teammates sharing those files need it at the same path.

## Safety rails

- Never changes Edit, Write, NotebookEdit, AskUserQuestion, ExitPlanMode or Todo output
- In Claude Code the hook runs for every tool so each call is logged, but only output of Bash, Read,
  Grep, Glob, WebFetch, WebSearch, Task, Agent and MCP tools can change, and only in text fields
  (`stdout`, `stderr`, `content`, `output`, `result`, `text`, `file`). If you installed an earlier
  build, rerun `piggybank init`
- Lists in other fields are not rewritten, so repeated Glob and Grep file lists (`filenames`) and
  WebSearch results (`results`) are **not** deduplicated
- File reads (`Read`, `view`, `*read_file`) are never cleaned or partly elided; only whole-output
  dedup applies, because exact-match edits need the real lines
- Outputs under 256 bytes are left alone, because a Marker would cost more than it saves

## Config (env)

| Var | Default | |
|---|---|---|
| `PIGGY_OFF` | `0` | `1` disables the hook |
| `PIGGY_MIN_BYTES` | `256` | ignore smaller outputs |
| `PIGGY_RUN` | `8` | min substantive lines in a Run (at least 2) |
| `PIGGY_IDLE_MIN` | `60` | forget a Session after this idle gap; `0` never does |
| `PIGGY_HOME` | `~/.cache/piggybank` | state dir (`$XDG_CACHE_HOME/piggybank` if that is set) |
| `PIGGY_SESSION` | `default` | Session for `filter` without `--session` |

## `piggybank stats`

For example:

```
sessions        12
calls           1840
hits            311
bytes in/out    9800000 -> 6100000  (-37.8%)
```

This is hook activity only, not a savings claim: bytes are not billed tokens.

## `piggybank bill`

Token usage from your Claude Code transcripts: input, cache-write, cache-read and output per model,
priced from a built-in table of per-model API prices. A model missing from the table is shown as
`(unpriced)`. It shows what a conversation cost, not what piggybank saved. Subagent transcripts are
added into their parent conversation. A transcript that can't be read, or a `--price` that can't be
parsed, is an error.

```sh
piggybank bill                        # conversations in the hook log, subagents included
piggybank bill path/to/<id>.jsonl     # chosen transcripts
piggybank bill --price 3,3.75,0.30,15 # input, cache-write, cache-read, output per 1M tokens
```

For each conversation it also lists calls that succeeded but are missing from the hook log
(`never ran`). Failed and denied calls are left out, because Claude Code doesn't send them to
`PostToolUse`.

## Build

```sh
cargo build --release   # target/release/piggybank
cargo test
git tag v0.1.0 && git push --tags   # CI builds 5 targets + sha256 and publishes the release
```

MIT OR Apache-2.0
