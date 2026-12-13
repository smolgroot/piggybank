# Configuration

piggybank works with no configuration. A few environment variables change its behavior, and a few more change what the install script does.

## Environment variables

| Var | Default | |
|---|---|---|
| `PIGGY_OFF` | `0` | `1` disables the hook |
| `PIGGY_MIN_BYTES` | `256` | ignore smaller outputs |
| `PIGGY_RUN` | `8` | min substantive lines in a **Run** (at least 2) |
| `PIGGY_IDLE_MIN` | `60` | forget a **Session** after this idle gap; `0` never does |
| `PIGGY_HOME` | `~/.cache/piggybank` | state dir (`$XDG_CACHE_HOME/piggybank` if that is set) |
| `PIGGY_SESSION` | `default` | Session for `filter` without `--session` |

## Installer

The install script downloads the latest release, checks its sha256, installs the binary to `~/.local/bin` and wires the hooks and skill into whichever of `~/.claude` and `~/.copilot` it finds. It supports Linux and macOS, x86_64 and arm64.

| Var | Default | |
|---|---|---|
| `PIGGY_VERSION` | `latest` | release to install |
| `PIGGY_BIN_DIR` | `~/.local/bin` | where to put the binary |
| `PIGGY_INIT` | `auto` | harness for `init`: `claude`, `copilot`, `all` or `auto` |
| `PIGGY_NO_INIT` | `0` | `1` skips hook setup |

Add `~/.local/bin` to your `PATH` so the agent can run `piggybank show`, and restart your agent.
