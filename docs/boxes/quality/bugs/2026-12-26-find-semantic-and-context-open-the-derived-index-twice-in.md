---
kind: entry
status: open
title: find semantic and context open the derived index twice in one answer, so the two reads can be of different states
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-26
---

**Summary:** each `read_fresh` call answers from one state since b69415d5f, but two calls in one answer can hold two states when another process refreshes the index in between.

- `semantic_page` in `src/librarian/tools/find_semantic_derived.rs`: the widening `loop` calls `read_fresh` in each pass. The documents are read in the first pass only (`first_read`), the chunks in every pass, so a chunk of a widened pass can name a document that the first pass did not see.
- `src/librarian/tools/context_derived.rs`: `discover` reads the documents, then a second `read_fresh` reads `augmentation_shapes`.

**Evidence:** by reading only, 2026-12-26 (the review of the fix of [[2026-12-25-a-reader-through-open-fresh-runs-its-queries-with-no]], then checked in the code). No wrong answer was reproduced.

**Fix direction:** `context`: read the shapes under the `Fresh` that `discover` holds. The widening loop: keep one `Fresh` over the passes, but the KNN runs between them, so weigh how long the snapshot is then held.
