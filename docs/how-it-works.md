# How it works

When your agent runs a tool and gets back output it has already seen in this conversation, piggybank swaps the repeat for a one-line pointer. Anything new passes through, and the full text is always one command away.

![A repeated output becomes one Marker](/marker.gif)

## What happens to each output

The bytes a tool returns are the **Original**. piggybank only compares an Original with earlier Originals of the same **Session**. Text it leaves out is replaced by a **Marker**, a one-line pointer that names the Original it stands for. Every elided Original can be read back byte for byte: see [Lossless](./lossless).

piggybank sits on the PostToolUse hook. For each tool output it does the following, in order.

1. **Whole-output dedup**: the output is identical to an earlier one in this **Session**, so it becomes one **Marker**.
2. **Run dedup**: a **Run** of at least 8 substantive lines that appears contiguously and in the same order in one earlier **Original** of this Session becomes one Marker naming that output. Only lines the model was shown unchanged there count, not ones that were elided, collapsed or cleaned. A line is substantive if it has 8 or more bytes after trimming; shorter and blank lines may sit inside a Run but don't count. So a test rerun with one new failure keeps the new part.
3. In the lines that stay, piggybank strips ANSI codes, `\r` progress-bar redraws, CRLF line endings and trailing spaces, and collapses 3 or more identical consecutive lines into one plus a Marker. If characters were stripped, a last-line Marker says so.

## When nothing changes, and what a Marker looks like

If the result of steps 2 and 3, Markers included, is not shorter than the Original, the Original passes through untouched. A repeat of an output that was shown shortened gets a Marker that says that, not that the text is already in context.

Before a dedup Marker is written, the stored bytes are compared with the new output. A hash match alone never hides anything.

A Marker looks like this:

```
[oink#3fa91c02d1: identical to earlier output of Bash `cargo test`, already in context. Full text: `piggybank show 3fa91c02d1`]
```

See [Lossless](./lossless) for what `piggybank show` returns, [Sessions](./sessions) for when piggybank forgets, and [Safety rails](./safety-rails) for what is never changed.
