# Install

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

Next: [Harnesses](./harnesses) explains what `init` hooks into, and how to set it up by hand.
