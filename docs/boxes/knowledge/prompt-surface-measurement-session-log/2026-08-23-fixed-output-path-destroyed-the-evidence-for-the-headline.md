---
kind: entry
status: done
title: Fixed output path destroyed the evidence for the headline figure
closed: 2026-08-23
created: 2026-08-23
entry_kind: friction
status_since: 2026-08-23
archived: 2026-12-01
---

## F-1 — Fixed output path destroyed the evidence for the headline figure

**Valid:** invariant
**Status:** fixed

**Observed:** `capture.py` wrote every capture to one hard-coded filename. The
`--bare` run therefore overwrote the default-mode capture, and the copy taken
afterwards copied the *bare* file. Both artefacts ended byte-identical (md5
`77c6b52f…`), so the evidence for the 196k-char split had silently destroyed
itself.

**Why it hid:** identical files look exactly like a successful copy. Nothing
errored. The defect was only found because a verification agent md5'd them.

**Fix:** the output path is now required on argv and an existing file is refused
rather than clobbered. Re-captured and re-measured rather than patching the old
arithmetic.

**Rests on:** the general principle that a measurement script must not be able to
overwrite a prior measurement — a capture tool with a constant output path is a
one-shot instrument wearing a repeatable one's interface.

**Index row:** | F-1 | Fixed output path destroyed the evidence for the headline figure | fixed (blast-radius 2026-08-26; the SIBLING eval kept the same code until F-36, 2026-08-27) |
