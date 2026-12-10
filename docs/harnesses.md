# Harnesses

Your AI coding agent runs tools and reads what they print. piggybank plugs into the agent so it can check that output before the agent reads it. One command sets this up, and the same command takes it out again.

![piggybank init hooking piggybank into a project](/init.gif)

## How it plugs in

piggybank hooks into the harness, the program that runs your agent's tools. After each tool call, the harness hands the output to piggybank. If the output repeats an Original from the same Session, piggybank hands back a one-line **Marker** instead. Otherwise the output passes through unchanged.

| Harness | How | Replace mechanism |
|---|---|---|
| Claude Code | `PostToolUse` and `PreCompact` in `~/.claude/settings.json` | `hookSpecificOutput.updatedToolOutput` (same shape as the tool's own output) |
| GitHub Copilot CLI / cloud agent (**experimental**: not tested against a real session) | `postToolUse` in `~/.copilot/hooks/piggybank.json` or `.github/hooks/` | `modifiedResult.textResultForLlm` |
| Anything else that can pipe text | `cmd \| piggybank filter --session $ID --label "cmd"` | stdout |

`filter` only dedups UTF-8 text. Any other input is passed through byte for byte.

The [install](./install) commands run `init` for you; see [Configuration](./configuration) for the installer variables.

## Reference: `piggybank init`

`piggybank init claude|copilot|all|auto [--project] [--remove]`

- `auto` picks whichever of `~/.claude` and `~/.copilot` exists.
- It also installs a short skill that explains **Markers** to the agent.
- It is safe to rerun, and it backs up a JSON file before changing it. A settings file it can't parse is left alone with an error.
- `--remove` undoes it.
- `--project` writes to `.claude/` or `.github/` in the current directory.

It prints a line for each thing it wired up, for example:

```
✓ claude hooked → /home/you/.claude/settings.json
✓ skill installed → /home/you/.claude/skills/piggybank/SKILL.md

Done. Restart your agent. `piggybank stats` shows hook activity.
```

Piped to a file, it prints the same lines without color.

The hook command holds the absolute path of your `piggybank` binary, so teammates sharing those files need it at the same path.
