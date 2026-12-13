# Build

piggybank is a single Rust binary. Build it, test it, and run the same checks CI runs:

```sh
cargo build --release   # target/release/piggybank
cargo test
scripts/check           # what CI runs
```

## Docs GIFs

Each VHS tape under `docs/demo/` renders a GIF the docs use. CI doesn't run VHS, so re-render locally and commit the GIFs:

```sh
cargo build --release && PATH=$PWD/target/release:$PATH scripts/render-gifs.sh
```

## Release

To release, bump the version, tag and push; CI builds 5 targets with sha256 and publishes the release.

1. Set `version` in `Cargo.toml` (and `Cargo.lock`) to the new version. The npm job fails if the tag and `Cargo.toml` differ.
2. Point the skill's install-guide link in `skills/piggybank/SKILL.md` at the new tag (`.../blob/v<version>/README.md#install`), and the identical copy in `.agents/skills/piggybank/SKILL.md`. The skill links a tag, not `main`, so the link must name a tag that exists once you push it. Do this in the same commit, merge it, then tag.
3. Tag and push:

```sh
git tag v0.1.0 && git push --tags
```

## npm release

The same tag push also publishes to npm. The `npm` job in the release workflow runs after the binaries are uploaded:

1. It downloads the release archives and checks each against its `.sha256`.
2. It unpacks each binary into its platform package.
3. It sets every package version from the tag, failing if the tag and `Cargo.toml` differ.
4. It publishes with trusted publishing and `--provenance`, with no token. The five `@smolgroot/piggybank-<os>-<cpu>` packages go first and `@smolgroot/piggybank` last.

If npm fails, rerun the `npm` job on its own; it never touches the GitHub release, and already-published packages are skipped.

To check a release without publishing, run the `npm-dry-run` workflow from the Actions tab with an existing tag (for example `v0.1.1`). It runs every step, ending in `npm publish --dry-run` on each package.

Before the first publish, configure trusted publishing for all six packages on npmjs.com (workflow `release.yml`).

### Promoting `next` to `latest`

v0.1.2, the first npm release, is published under the `next` dist-tag. After checking it with `npx @smolgroot/piggybank@next init`, promote it once:

```sh
for p in @smolgroot/piggybank @smolgroot/piggybank-linux-x64 @smolgroot/piggybank-linux-arm64 \
  @smolgroot/piggybank-darwin-x64 @smolgroot/piggybank-darwin-arm64 @smolgroot/piggybank-win32-x64; do
  npm dist-tag add "$p@0.1.2" latest
done
```

Every later release publishes straight to `latest`.

## License

Licensed under the MIT license.
