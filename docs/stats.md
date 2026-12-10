# stats

`piggybank stats` shows what the hook has done: how many tool outputs it saw and how many it swapped for a short pointer, and how many bytes went in and came out.

![piggybank stats after a repeated output](/stats.gif)

## What the numbers mean

For example (illustrative numbers):

```
sessions  12
calls     1,840
hits      311     ███░░░░░░░░░░░░░░░░░ 16.9%
bytes     9.8 MB → 6.1 MB
saved     3.7 MB  ████████░░░░░░░░░░░░ 37.8%
```

- `sessions`: **Sessions** the hook has seen.
- `calls`: tool outputs the hook was handed.
- `hits`: outputs swapped for a Marker. The gauge is hits as a share of calls.
- `bytes`: bytes handed to the hook, then bytes it handed back.
- `saved`: the difference. The gauge is that difference as a share of the bytes handed in.

This is hook activity only, not a savings claim: it counts bytes, not billed tokens. For what a conversation cost, see [bill](./bill).
