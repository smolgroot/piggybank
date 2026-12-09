# Build

```sh
cargo build --release   # target/release/piggybank
cargo test
scripts/check           # what CI runs
git tag v0.1.0 && git push --tags   # CI builds 5 targets + sha256 and publishes the release
```

Licensed MIT OR Apache-2.0.
