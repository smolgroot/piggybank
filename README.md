<!-- Logo placeholder: add the piggybank logo here. -->

# Don't let your agent pay twice. Feed the piggy bank, not the meter. 🐖

[![ci](https://github.com/smolgroot/piggybank/actions/workflows/ci.yml/badge.svg)](https://github.com/smolgroot/piggybank/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/smolgroot/piggybank)](https://github.com/smolgroot/piggybank/releases)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

No savings percentage promised: bytes are not billed tokens. Run `piggybank bill` to see what your own conversations cost.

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

```sh
curl -fsSL https://raw.githubusercontent.com/smolgroot/piggybank/main/install.sh | sh
```

![piggybank demo](docs/demo/demo.gif)

- 🐖 **Lossless**: `piggybank show <id>` returns every elided byte of the Original.
- 🐖 **Fails open**: bad input or an error means your agent sees the tool's own output.
- 🐖 **Under 1 MB**: one small Rust binary.

Works with Claude Code and GitHub Copilot (Copilot is experimental).

**[Read the docs](https://smolgroot.github.io/piggybank/)** for how it works, configuration and building.

## License

MIT OR Apache-2.0
