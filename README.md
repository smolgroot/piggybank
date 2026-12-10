<div align="center">

<img src="docs/public/piggybank-animated.svg" alt="piggybank" width="200">

<p>Your AI agents repeat the same commands,<br> re-send the same results to their LLM,<br> and you pay token usage each time.</p>

<h1><code>piggybank</code> remembers and keeps the change</h1>

<p>A Rust PostToolUse hook for your AI harness that trims tool output and <b>cuts real API bills.</b></p>

<a href="https://github.com/smolgroot/piggybank/actions/workflows/ci.yml"><img alt="ci" src="https://img.shields.io/github/actions/workflow/status/smolgroot/piggybank/ci.yml?style=flat-square&label=ci&labelColor=000000"></a>
<a href="https://github.com/smolgroot/piggybank/releases"><img alt="release" src="https://img.shields.io/github/v/release/smolgroot/piggybank?style=flat-square&labelColor=000000&color=ee5f86"></a>
<a href="LICENSE"><img alt="license" src="https://img.shields.io/badge/license-MIT-ee5f86?style=flat-square&labelColor=000000"></a>
<a href="https://skills.sh/smolgroot/piggybank/piggybank"><img alt="skills.sh" src="https://img.shields.io/badge/skills.sh-piggybank-ee5f86?style=flat-square&logo=vercel&logoColor=white&labelColor=000000"></a>
<a href="https://crates.io/crates/piggybank"><img alt="crates.io" src="https://img.shields.io/badge/crates.io-piggybank-ee5f86?style=flat-square&logo=rust&logoColor=white&labelColor=000000"></a>

</div>

---

Agents re-run the same commands and re-read the same files, and each repeat goes back into the context. It is billed again on every later turn.

Before, the same output a second time:

```
test suite::case_01 ... ok (7 ms)
test suite::case_02 ... ok (14 ms)
test suite::case_03 ... ok (21 ms)
... 9 more lines
test result: ok. 12 passed; 0 failed
```

After, one **Marker**:

```
[oink#3fa91c02d1: identical to earlier output of Bash `cargo test`, already in context. Full text: `piggybank show 3fa91c02d1`]
```

## Install

With Node installed (Linux, macOS and Windows):

```sh
npx @smolgroot/piggybank init
```

Or without Node (Linux and macOS):

```sh
curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh
```

Both put the binary in `~/.local/bin` (`%LOCALAPPDATA%\piggybank\bin` on Windows; set `PIGGY_BIN_DIR` to change it) and hook it into your agent. **That directory must be on your `PATH`**: Markers tell the agent to run `piggybank show`, and `init` warns if it isn't. It never edits your shell config.

To upgrade, rerun `npx @smolgroot/piggybank@latest init`. It replaces the binary and prints the old and new versions. `init --remove` unhooks piggybank but leaves the binary, so delete it yourself if you want it gone.

Release archives carry signed build provenance: check one with `gh attestation verify <archive> --repo smolgroot/piggybank` ([details](https://smolgroot.github.io/piggybank/install#verify-a-download)).

![piggybank demo](docs/public/demo.gif)

- 🐖 **Lossless**: `piggybank show <id>` returns every elided byte of the Original.
- 🐖 **Fails open**: bad input or an error means your agent sees the tool's own output.
- 🐖 **Under 1 MB**: one small Rust binary.

Works with Claude Code and GitHub Copilot (Copilot is experimental).

**[Read the docs](https://smolgroot.github.io/piggybank/)** for how it works, configuration and building.

## License

[MIT](LICENSE)
