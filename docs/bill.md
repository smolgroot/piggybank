# bill

`piggybank bill` reads your Claude Code transcripts and shows what each conversation cost. It shows what a conversation cost, not what piggybank saved.

![piggybank bill on a sample transcript](/bill.gif)

## Usage

```sh
piggybank bill                        # conversations in the hook log, subagents included
piggybank bill path/to/<id>.jsonl     # chosen transcripts
piggybank bill --price 3,3.75,0.30,15 # input, cache-write, cache-read, output per 1M tokens
```

## What it shows

- Token usage per model: input, cache-write, cache-read and output.
- Prices from a built-in table of per-model API prices, or from `--price`. A model missing from the table is shown as `(unpriced)`.
- Subagent transcripts are added into their parent conversation.
- For each conversation, calls that succeeded but are missing from the hook log (`never ran`). Failed and denied calls are left out, because Claude Code doesn't send them to `PostToolUse`.

A transcript that can't be read, or a `--price` that can't be parsed, is an error.
