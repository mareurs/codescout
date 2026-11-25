---
kind: entry
status: open
title: doc(move) does not rewrite citations inside committed files/**/*.md of a box
anchors:
- src/librarian/tools/mv.rs sha256:fa5a4ca42537c68dff0aa1a027e18f1aef0a14b6914c460f1964dd19517717d3
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `doc(move)` takes its rewrite candidates from `list_checkout_paths`, which now skips the `files/` and `.hidden/` folders of a collection. A committed `files/<key>/notes.md` that cites `[[key]]` keeps the old key after a move.

**Seen by:** the Task 1 and final reviews of the box-files plan (docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md). Not re-derived on HEAD by the filer.

**Fix:** decide whether attached markdown is a citation holder. If yes, give `mv` a candidate list that keeps entry-file folders.
