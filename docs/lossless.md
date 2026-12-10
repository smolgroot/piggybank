# Lossless

piggybank never throws anything away. Every piece of output it hides is saved on your machine first, and one command brings it back exactly as the tool printed it.

![piggybank show returns the Original](/show.gif)

## What the guarantee covers

**Lossless** means that `piggybank show <id>` returns every elided **Original** byte for byte, where `<id>` is the one a **Marker** names. The reasoning is recorded in [ADR-0001](https://github.com/smolgroot/piggybank/blob/main/docs/adr/0001-lossless-means-original-bytes.md).

The Original is stored locally before anything is changed. For a **Whole-output dedup** Marker (one that replaces an entire output already seen in this **Session**), a cleanup Marker or a collapsed-lines Marker, `show` returns the whole output; for a **Run** Marker, it returns exactly the elided lines.

## Deleting Originals and failing open

`piggybank reset --all` deletes the stored Originals, after which old ids no longer resolve.

The hook **fails open**: bad input, an unknown payload or an error means no output, so your agent sees the tool's own result. Input that isn't valid UTF-8 or JSON is passed through unchanged.
