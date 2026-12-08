# Lossless means the Original bytes; cleanup changes only what the model sees

piggybank promises to be **Lossless**: `piggybank show <id>` returns every elided **Original** byte for byte. So the hook stores the **Original** before it changes anything. Cleanup (removing ANSI codes, collapsing progress-bar redraws and repeated lines) may still shorten what the model sees, but each cleanup **Marker** carries an id that leads back to the **Original**. `Read` output is never cleaned: the agent's exact-match edits depend on its real lines, so `Read` output only ever gets replaced by a whole-output **Marker**.

We chose the strict meaning because it is what sets piggybank apart from lossy compressors, and because it can be tested: `show` must return the **Original** exactly.

## Considered Options

- **"No information lost"**: cleanup counts as harmless and the cleaned text is what gets stored. This is how the first prototype worked. We dropped it because `show` could not return the tool's real output, and cleaned `Read` output could break edits.
- **No cleanup at all**: the simplest guarantee, but it gives up cheap savings on noisy command output, which can be recovered with `show` anyway.
