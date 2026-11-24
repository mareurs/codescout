---
kind: entry
status: open
title: freshness reads a reviewed event as stale when the event is written into the document as text
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-24
---

**What happens:** `freshness::compute` (`src/librarian/freshness.rs`) says `stale` when the file's mtime is later than the newest `reviewed` event's `created_at`. When an event is also written into the document as a text section, the file write comes after the event's `created_at`, so the document reads `stale` right after its own review. Every later `note`, `intent` or `verdict` that writes a section moves the mtime again.

**Verified:** on branch `feat/e7a-cutover-d12-20261124` (R3 made every non-ledger document an event home), `cargo test --test librarian timemachine_full_chain` fails with `freshness_at_as_of` `stale` instead of `fresh`. The row's `file_mtime` was 1795555109716 and the `reviewed` event's `created_at` 1795555109713. The same test passes on `experiments` (fce381e47), where that document gets no twin.

**Not run, from reading:** the derived arm of `get` (`src/librarian/tools/get_derived.rs`) makes the same comparison with the section's `created_at_ms` and the file's own mtime, so a `reviewed` section in a checkout that reads the derived index should read `stale` too. The E7a fix wave reports that it already does for a single-writer document on `experiments`.

**Decision (operator, 2026-11-25):** E7a contains it: the live old-catalog arm writes a text twin only for a single-writer document, as before. The derived arm keeps R3. The freshness model stays as it is until E7e (reads on the derived index).

**Options still open for E7e:** (A) a twin write keeps the file's previous mtime; (B) keep the time of the last content edit apart from the file mtime and read it in `get`, `state_at` and `workspace_state_at`, so that event-section writes do not count (cleanest, largest); (C) accept `stale` after a review (contradicts the law `artifact-freshness-requires-a-reviewed-event-not-a-refresh`).
