---
kind: entry
status: fixed
title: A derived index refresh rereads every uncommitted markdown file on each write
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Observed:** on an opted-in checkout, each derived write (`create`, `append_entry`, `event_create`) refreshes `derived.db`, and the incremental plan rereads every uncommitted markdown document, not only the one the write changed. Measured in `docs/research/data/2026-11-24-e6b-derived-writes.txt` (E6b Task 16, release build, `/dev/shm`): `refresh_at` costs 82 ms with one uncommitted document and 1474 ms with 102, about 14 ms per document. A back-to-back `append_entry` took about 1060 ms with 60 uncommitted notes in the tree. The refresh runs inside `.codescout/checkout.lock`, so the lock hold grows with the same count.

**Where:** `src/librarian/derived/changes.rs`, `plan`: `paths` gets `changed` plus every `stored_layer` path plus every `layer.rows` path (about :108-112 on branch `feat/e6b-derived-writes-20261123`, commit `e5f56627d`).

**Expected:** a write's refresh costs about the same with one uncommitted document or a hundred: it rereads the paths whose bytes changed since the stored layer (by mtime/size or sha), not the whole layer.

**Not known:** whether the full reread is needed for correctness (a stored layer entry whose file changed outside codescout); the fix must keep that case.

## Closed

Commit 102bf0ffa (ancestor of HEAD) makes plan() in src/librarian/derived/changes.rs skip a dirty file whose layer row holds the same state and sha256 as the stored row. Tree-diff paths and rows with no hash are still read, and the test a_dirty_file_whose_layer_row_did_not_change_is_not_read_again covers it.
