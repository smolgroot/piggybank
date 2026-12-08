# piggybank

piggybank replaces tool output that an agent has already seen in its current session with a short pointer, without losing anything.

## Language

**Original**:
The exact bytes a tool returned, before piggybank touched them.
_Avoid_: Raw output, clean output

**Marker**:
A one-line `[oink#id: …]` pointer that stands in for elided text and names the **Original** it came from.
_Avoid_: Placeholder, stub

**Lossless**:
The guarantee that `piggybank show <id>` returns every elided **Original** byte for byte.
_Avoid_: Near-lossless, no information lost

**Whole-output dedup**:
Replacing an entire tool output with a **Marker** because an identical **Original** was already seen in the same **Session**.

**Run**:
A block of consecutive lines that appears contiguously and in the same order in one earlier **Original** of the same **Session**.
_Avoid_: Repeated lines, seen lines

**Session**:
The context of one agent in one conversation: the main agent and each subagent are separate **Sessions**. Outputs are only ever deduplicated against earlier outputs of the same **Session**.
