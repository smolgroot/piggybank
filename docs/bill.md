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

For example, on the sample transcript in the GIF above:

```
╭─────────────────┬───────┬─────────────┬────────────┬────────┬─────────╮
│ model           │ input │ cache-write │ cache-read │ output │    cost │
├─────────────────┼───────┼─────────────┼────────────┼────────┼─────────┤
│ claude-opus-5-5 │ 1,650 │      21,300 │     38,400 │  2,870 │ $0.1782 │
╰─────────────────┴───────┴─────────────┴────────────┴────────┴─────────╯
never ran: none

TOTAL  64,220 tokens  $0.1782
  claude-opus-5-5  ████████████████████ 100.0%
```

- Token usage per model: input, cache-write, cache-read and output.
- Prices from a built-in table of per-model API prices, or from `--price`. A model missing from the table is shown as `unpriced`, and the TOTAL line says `(some models unpriced)`.
- Subagent transcripts are added into their parent conversation. When there is more than one conversation, or a conversation includes subagent transcripts, each table has a `--- conversation` heading and a `total` row.
- The TOTAL line adds up every conversation, and the gauge under it shows each model's share of the cost.
- For each conversation, calls that succeeded but are missing from the hook log (`never ran`). Failed and denied calls are left out, because Claude Code doesn't send them to `PostToolUse`.

A transcript that can't be read, or a `--price` that can't be parsed, is an error.
