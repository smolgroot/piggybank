# How it works

piggybank sits on the PostToolUse hook. For each tool output it does the following, in order.

1. **Whole-output dedup**: the output is identical to an earlier one in this **Session**, so it becomes one **Marker**.
2. **Run dedup**: a **Run** of at least 8 substantive lines that appears contiguously and in the same order in one earlier **Original** of this Session becomes one Marker naming that output. Only lines the model was shown unchanged there count, not ones that were elided, collapsed or cleaned. A line is substantive if it has 8 or more bytes after trimming; shorter and blank lines may sit inside a Run but don't count. So a test rerun with one new failure keeps the new part.
3. In the lines that stay, piggybank strips ANSI codes, `\r` progress-bar redraws, CRLF line endings and trailing spaces, and collapses 3 or more identical consecutive lines into one plus a Marker. If characters were stripped, a last-line Marker says so.

If the result of steps 2 and 3, Markers included, is not shorter than the Original, the Original passes through untouched. A repeat of an output that was shown shortened gets a Marker that says that, not that the text is already in context.

Before a dedup Marker is written, the stored bytes are compared with the new output. A hash match alone never hides anything.

A Marker looks like this:

```
[oink#3fa91c02d1: identical to earlier output of Bash `cargo test`, already in context. Full text: `piggybank show 3fa91c02d1`]
```

Here is the same thing live: the first run passes through, the identical second run becomes one Marker.

![A repeated output becomes one Marker](/shots/marker.png)

See [Lossless](./lossless) for what `piggybank show` returns, [Sessions](./sessions) for when piggybank forgets, and [Safety rails](./safety-rails) for what is never changed.
