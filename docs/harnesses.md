# Harnesses

| Harness | How | Replace mechanism |
|---|---|---|
| Claude Code | `PostToolUse` and `PreCompact` in `~/.claude/settings.json` | `hookSpecificOutput.updatedToolOutput` (same shape as the tool's own output) |
| GitHub Copilot CLI / cloud agent (**experimental**: not tested against a real session) | `postToolUse` in `~/.copilot/hooks/piggybank.json` or `.github/hooks/` | `modifiedResult.textResultForLlm` |
| Anything else that can pipe text | `cmd \| piggybank filter --session $ID --label "cmd"` | stdout |

`filter` only dedups UTF-8 text. Any other input is passed through byte for byte.

## `piggybank init`

`piggybank init claude|copilot|all|auto [--project] [--remove]` sets up a harness by hand (`auto` picks whichever of `~/.claude` and `~/.copilot` exists). It also installs a short skill that explains **Markers** to the agent. It is safe to rerun and backs up a JSON file before changing it; a settings file it can't parse is left alone with an error. `--remove` undoes it. `--project` writes to `.claude/` or `.github/` in the current directory. The hook command holds the absolute path of your `piggybank` binary, so teammates sharing those files need it at the same path.

![piggybank init in a project](/shots/init.png)

The install script runs `init` for you; see [Configuration](./configuration) for the installer variables.
