# `piggybank bill`

Token usage from your Claude Code transcripts: input, cache-write, cache-read and output per model, priced from a built-in table of per-model API prices. A model missing from the table is shown as `(unpriced)`. It shows what a conversation cost, not what piggybank saved. Subagent transcripts are added into their parent conversation. A transcript that can't be read, or a `--price` that can't be parsed, is an error.

```sh
piggybank bill                        # conversations in the hook log, subagents included
piggybank bill path/to/<id>.jsonl     # chosen transcripts
piggybank bill --price 3,3.75,0.30,15 # input, cache-write, cache-read, output per 1M tokens
```

Run on a small sample transcript, it looks like this:

![piggybank bill on a sample transcript](/shots/bill.png)

For each conversation it also lists calls that succeeded but are missing from the hook log (`never ran`). Failed and denied calls are left out, because Claude Code doesn't send them to `PostToolUse`.
