#!/usr/bin/env node
// Launcher: runs the native binary from the matching platform package. Never downloads anything.
"use strict";
const { spawnSync } = require("child_process");
const path = require("path");

const platform = `${process.platform}-${process.arch}`;
const exe = process.platform === "win32" ? "piggybank.exe" : "piggybank";

let bin;
try {
  const pkgJson = require.resolve(`@smolgroot/piggybank-${platform}/package.json`);
  bin = path.join(path.dirname(pkgJson), exe);
} catch {
  console.error(
    `piggybank: no prebuilt binary for ${platform} (the platform package was not installed).\n` +
      `Install with install.sh (https://github.com/smolgroot/piggybank#install) ` +
      `or download a binary from https://github.com/smolgroot/piggybank/releases`
  );
  process.exit(1);
}

const r = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
if (r.error) {
  console.error(`piggybank: could not run ${bin}: ${r.error.message}`);
  process.exit(1);
}
process.exit(r.status === null ? 1 : r.status);
