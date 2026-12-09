# Build

```sh
cargo build --release   # target/release/piggybank
cargo test
scripts/check           # what CI runs
```

To release, tag and push; CI builds 5 targets with sha256 and publishes the release:

```sh
git tag v0.1.0 && git push --tags
```

## npm release

The same tag push also publishes to npm. The `npm` job in the release workflow runs after the binaries are uploaded. It downloads the release archives, checks each against its `.sha256`, unpacks each binary into its platform package, sets every package version from the tag (failing if the tag and `Cargo.toml` differ), and publishes with trusted publishing and `--provenance`, with no token. The five `@smolgroot/piggybank-<os>-<cpu>` packages go first and `piggybank` last.

If npm fails, rerun the `npm` job on its own; it never touches the GitHub release, and already-published packages are skipped.

To check a release without publishing, run the `npm-dry-run` workflow from the Actions tab with an existing tag (for example `v0.1.1`). It runs every step, ending in `npm publish --dry-run` on each package.

Before the first publish, configure trusted publishing for all six packages on npmjs.com (workflow `release.yml`).

### Promoting `next` to `latest`

v0.1.2, the first npm release, is published under the `next` dist-tag. After checking it with `npx @smolgroot/piggybank@next init`, promote it once:

```sh
for p in piggybank @smolgroot/piggybank-linux-x64 @smolgroot/piggybank-linux-arm64 \
  @smolgroot/piggybank-darwin-x64 @smolgroot/piggybank-darwin-arm64 @smolgroot/piggybank-win32-x64; do
  npm dist-tag add "$p@0.1.2" latest
done
```

Every later release publishes straight to `latest`.

Licensed under the MIT license.
