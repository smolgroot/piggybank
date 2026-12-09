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

Licensed under the MIT license.
