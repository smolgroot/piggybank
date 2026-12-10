# stats

`piggybank stats` shows what the hook has done: how many tool outputs it saw and how many it swapped for a short pointer, and how many bytes went in and came out.

![piggybank stats after a repeated output](/stats.gif)

## What the numbers mean

For example (illustrative numbers):

```
sessions        12
calls           1840
hits            311
bytes in/out    9800000 -> 6100000
```

- `sessions`: **Sessions** the hook has seen.
- `calls`: tool outputs the hook was handed.
- `hits`: outputs swapped for a Marker.
- `bytes in/out`: bytes handed to the hook, and bytes it handed back.

This is hook activity only, not a savings claim: it counts bytes, not billed tokens. For what a conversation cost, see [bill](./bill).
