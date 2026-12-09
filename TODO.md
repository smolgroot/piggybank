# piggybank TODO

Rule for everything below: stay a hook. No proxy, no LLM calls, no command rewriting,
no persona. Lossless, or recoverable with `piggybank show`. p99 < 2 ms is the target, not yet a guarantee (#10).

Where the money goes on a cached agent session (relative to the base input price):
new input 1.0x, cache write 1.25x, cache read 0.1x, output roughly 5x (and often more
than half the bill). A hook mostly cuts cache writes and later cache reads, and it must
never add turns, because every extra turn re-reads the whole context and writes more output.

## P0: prove it on the bill
- [x] `piggybank bill`: read Claude Code transcripts (`transcript_path`, JSONL `usage`:
      input, cache_creation, cache_read, output) and report real cost per session, not bytes/4
- [ ] `piggybank ab`: switch the hook on and off per session, compare paired cost and turns,
      print the median delta with a confidence interval. Refuse to claim a saving below noise
- [x] Log hook fires and misses (audit), so "saved nothing" and "never ran" can be told apart
- [ ] Publish one paired benchmark (SkillsBench or Terminal-Bench style) before marketing numbers

## P1: bigger savings, still lossless
- [ ] **Diff on re-read.** If a Read targets a file already read this session, return only
      the changed hunks plus a pointer to the earlier copy (old copy in context + diff = new file).
      Same for re-run commands: a test rerun returns only the new or changed lines
- [ ] **Unchanged-file short-circuit (PreToolUse).** If a Read targets a file whose mtime and
      size match the last read, deny with a one-line reason pointing to the earlier output.
      Saves the tool run and the whole re-read. Read only (Grep/Glob over trees are too costly to verify)
- [ ] **JSON compaction.** Pretty-printed JSON from MCP, WebFetch or `curl` -> minified JSON.
      Same data, often 20-40% fewer tokens
- [ ] **Blob elision.** Base64, minified bundles, lockfile dumps, long hex: replace runs longer than
      N bytes with `[oink#id: 48 KB base64]`, recoverable with `show`
- [ ] **Subagent output.** Dedup Task results; feed SubagentStop output into the session index
- [ ] Opt-in near-lossless mode: collapse table padding and long whitespace runs (off by default, A/B first)

## P2: fewer turns, healthier cache
- [ ] `bill` flags cache busts: idle gaps longer than the cache TTL followed by big cache_creation;
      suggest settings, don't act
- [ ] Never emit `additionalContext` or SessionStart text that varies per session (keeps prefixes stable)
- [ ] Opt-in output nudge (~15 tokens, appended at a stable position) only if the A/B shows a net win
- [ ] Watch for turn inflation: if a session runs many `piggybank show` calls, raise `PIGGY_RUN`
      or disable partial dedup for that tool automatically

## Perf: sub-2 ms p99
- [ ] Don't write blobs on first sight; write them only when a marker is emitted (the text is in hand then)
- [ ] One append-only binary state file per session (u64 hashes), not text files of hex
- [x] `opt-level = 3` instead of `"z"` if the size cost is small

## Hashing and safety
- [x] **Verify bytes on every hit.** Before emitting a whole-output marker, compare the text with the
      stored original; no match means no marker. The hash then only proposes, so a crafted collision
      (e.g. a malicious web page hashing like an earlier `git status`) can never hide content
- [ ] **xxh3-64 with a random per-install seed** for line and output hashes (replaces FNV):
      fastest on both short lines and big buffers, and collisions can't be crafted without the seed
- [ ] **BLAKE3 for blob ids, only if a shared or team cache ships**: tamper-proof, shareable ids.
      Computed only when a marker is emitted, so its cost doesn't matter
- [ ] Parse with `RawValue` and only rewrite the touched field; skip re-serializing the rest
- [ ] `hyperfine` CI gate: 1 KB, 100 KB and 1 MB payloads, fail above 2 ms p99 (excluding process spawn).
      The job exists but is report-only for v0.1.0 and some cases are over budget (#10)

## Harnesses
- [ ] Verify the Copilot skills folder (`~/.copilot/skills`) and the VS Code PascalCase hook reply format
- [ ] Adapters for Codex CLI, Gemini CLI and OpenCode where they allow replacing tool output
- [ ] Cursor hooks, if they gain output replacement

## Release
- [ ] Check that `piggybank` is free on crates.io, npm and Homebrew
      (crates.io free on 2026-12-09, not yet published; Homebrew not checked)
- [ ] Create the GitHub repo, run CI, tag v0.1.0, test `curl | sh` against the real release
      (released 2026-12-09; installer tested on Linux x86_64, macOS still to test)
- [ ] Windows installer (`install.ps1`)
- [ ] **npm wrapper** `piggybank` (free on 2026-12-08, also `@smolgroot/piggybank`): a thin real
      package, not a placeholder. One package per platform holding the binary, picked through
      `optionalDependencies` (esbuild/biome pattern), so `npx piggybank init` works everywhere,
      including Windows. Publish only once the first GitHub release exists
- [ ] **skills.sh listing**: no name to claim, skills there are keyed by GitHub owner/repo. Keep
      `skills/piggybank/SKILL.md` at the repo root path so `npx skills add smolgroot/piggybank`
      works, test that install, and the skill gets listed once people install it

## Won't do
- Proxy or API base-URL rewriting (that's headroom's space)
- LLM or heuristic summaries that drop information
- Rewriting the agent's commands (the main cause of rtk's turn inflation)
- Self-reported "tokens saved" headlines without a paired bill
