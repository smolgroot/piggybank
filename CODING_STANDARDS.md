# Coding standards

Read by the reviewer. Rules a linter can't hold; `scripts/check` holds the rest.

## Input piggybank can't parse passes through

The hook sits in the agent's path, so a surprise must leave the Original untouched ([ADR-0001](docs/adr/0001-lossless-means-original-bytes.md), [ADR-0002](docs/adr/0002-stay-a-hook.md)).

- Hook input that isn't valid UTF-8 or JSON is emitted unchanged, never dropped or lossily re-encoded.
- A file we write for the user (`settings.json`) that we can't read or parse is left alone, with an error. It is never overwritten.
- A transcript line, price or path we can't make sense of is reported, never guessed.

## Tests run on every OS

CI runs Linux, macOS and Windows, and local runs only cover one.

- Build temp paths without `::` (test thread names contain it) and without relying on case: macOS treats `Abc` and `abc` as one file.
- Tests that need `PIGGY_HOME` use `Command::env`, or the `test_home()` lock in `src/dedup.rs`.
