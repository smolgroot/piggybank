# npm ships platform packages, and init copies the binary out of node_modules

`npx piggybank init` installs piggybank from npm. The main package is a small JS launcher. Five per-platform packages (`@smolgroot/piggybank-<os>-<cpu>`), listed as optionalDependencies, carry the prebuilt release binaries, and npm installs only the one that matches the machine. When `init` runs from inside `node_modules` or the npx cache, it copies itself to the same stable directory `install.sh` uses (`~/.local/bin`, or `PIGGY_BIN_DIR`) and registers that path in the hook. It overwrites any existing copy, so rerunning `init` is how you upgrade. `init` registers its own absolute path, and npm clears the npx cache, so without the copy the hook would stop working without any error. Node version managers also move global installs when you switch Node versions.

## Considered Options

- **postinstall script that downloads from GitHub Releases**: one package, but it breaks under `--ignore-scripts`, pnpm 10's default of blocking install scripts, and proxies that only allow the npm registry.
- **All five binaries in one package**: simplest to publish, but every install downloads about five times the bytes it needs.
- **Hook command `npx -y piggybank hook`**: always current, but it adds Node startup, and possibly a registry check, to every tool call. ADR-0002 targets a 2 ms p99 for the hook.
- **Documenting only `npm i -g`**: the path still moves when nvm or fnm switches Node versions.

## Consequences

The copied binary has to be on PATH, because Markers tell the agent to run `piggybank show`. Like `install.sh`, `init` only warns when it isn't. `init --remove` unhooks but leaves the binary, because it can't tell whether `init` or `install.sh` put it there.
