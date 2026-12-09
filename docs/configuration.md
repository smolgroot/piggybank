# Configuration

| Var | Default | |
|---|---|---|
| `PIGGY_OFF` | `0` | `1` disables the hook |
| `PIGGY_MIN_BYTES` | `256` | ignore smaller outputs |
| `PIGGY_RUN` | `8` | min substantive lines in a **Run** (at least 2) |
| `PIGGY_IDLE_MIN` | `60` | forget a **Session** after this idle gap; `0` never does |
| `PIGGY_HOME` | `~/.cache/piggybank` | state dir (`$XDG_CACHE_HOME/piggybank` if that is set) |
| `PIGGY_SESSION` | `default` | Session for `filter` without `--session` |

## Installer

The install script is configured by `PIGGY_VERSION`, `PIGGY_BIN_DIR`, `PIGGY_INIT` and `PIGGY_NO_INIT=1`. It downloads the latest release, checks its sha256, installs the binary to `~/.local/bin` and wires the hooks and skill into whichever of `~/.claude` and `~/.copilot` it finds. Linux and macOS, x86_64 and arm64. Add `~/.local/bin` to your `PATH` so the agent can run `piggybank show`, and restart your agent.
