---
kind: entry
status: open
title: create's removal of the new file after a failed catalog commit ignores its own error, so a file can stay on disk with no row and no caller lists it
created: 2026-11-22
direction: collections
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus re-review of cecf7431d, outside scope; reported at src/librarian/tools/create.rs near line 742, not re-read by the controller
status_since: 2026-11-22
---

The re-review of the partial-write fix reported that `doc(create)` removes its new file when the catalog commit fails, and that the removal is `let _ = std::fs::remove_file(&full)`: a failed removal leaves the file on disk with no catalog row. `supersede` relies on that removal to say that a failed create needs no cover (`Written.new` is set only after `file_entry` returns). If the removal fails, the new decision file stays, and no caller lists it, records it or prints a commit line for it. Verify the line first; then make the removal's failure part of the refusal (name the file), and test it with a file that cannot be removed.
