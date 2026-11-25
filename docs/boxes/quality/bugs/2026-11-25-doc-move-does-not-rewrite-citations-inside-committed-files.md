---
kind: entry
status: fixed
title: doc(move) does not rewrite citations inside committed files/**/*.md of a box
anchors:
- src/librarian/tools/mv.rs sha256:fa5a4ca42537c68dff0aa1a027e18f1aef0a14b6914c460f1964dd19517717d3
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `doc(move)` takes its rewrite candidates from `list_checkout_paths`, which now skips the `files/` and `.hidden/` folders of a collection. A committed `files/<key>/notes.md` that cites `[[key]]` keeps the old key after a move.

**Seen by:** the Task 1 and final reviews of the box-files plan (docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md). Not re-derived on HEAD by the filer.

**Fix:** decide whether attached markdown is a citation holder. If yes, give `mv` a candidate list that keeps entry-file folders.

## Fix provenance

- **SHA:** `e9f99b5cfd3f089de63c80e9147ab1a10b49aeec` (`experiments`)
- **patch-id:** `47652f6ae1674e14e1a2a0657d78c49f3fbe3c5c`

## Closed

Fixed in e9f99b5cf (patch-id 47652f6ae1674e14e1a2a0657d78c49f3fbe3c5c). Reproduced on HEAD: a committed files/<key>/notes.md citing the moved key kept the old key, while the same move answer listed it in inbound_path_citations. Decision: a committed entry file is a citation holder (the candidates rule already says a file with no key can still cite one), never a key holder; a local .hidden/ file is never rewritten, because mv stages the rewritten files. scan.rs gains list_checkout_paths_and_entry_files; list_checkout_paths is unchanged for its other callers. Covered by a_move_rewrites_the_citations_of_a_committed_entry_file_and_no_local_one.
