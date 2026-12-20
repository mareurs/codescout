---
kind: entry
status: fixed-verified
title: box now replaces a Now section of several paragraphs with no note, so a status update deletes recorded history silently
closed: 2026-12-20
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 inbox -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-20
tool: box
---

**What happened (2026-12-18):** `codescout box quality/frictions now <entry> -` with a one-line status note, on an entry whose `## Now` held four paragraphs of replay history (commit ids, patch-ids, dates). `now` replaced all four with the one line, as `help now` documents ("replace the Now section"), and printed only the pending line. The loss was seen only because flush then refused the path as stuck and the diff was read. Six other entries in the same batch had no Now section, so nothing was lost there.

**Recovery:** `git checkout -- <path>`, append the line to the section by hand, commit by pathspec: four calls.

**Suggested fix:** when the replaced section holds more than the new text, print one note naming what was removed ("replaced a Now section of 4 paragraphs, 1046 bytes; the old text is in HEAD"), or take `--append` to add a paragraph.

**Fixed in e7f21475e (2026-12-18):** `now` prints `note: replaced a Now section of N paragraphs (B bytes) with M bytes; ... git diff -- <path> shows what it removed` when the old section was longer than the new text. A `--append` flag is not added. The "1 paragraphs" wording nit is fixed in the plural commit (2026-12-18).

## Closed

Fixed (read at the bytes of HEAD 523642634, 2026-12-21) by e7f21475e: `now` prints 'note: replaced a Now section of N paragraphs (X bytes) with Y bytes; ... git diff -- <path> shows what it removed' (src/cli/boxes/write/rewrite.rs:968, text asserted at rewrite.rs:4612-4634). Replay: a 3-paragraph Now replaced by a 12-byte one gave the note; a one-line Now gave none. Residual: the `--append` alternative the entry offered is not built.
