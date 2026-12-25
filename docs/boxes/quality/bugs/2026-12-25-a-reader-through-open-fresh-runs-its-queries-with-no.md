---
kind: entry
status: open
title: a reader through open_fresh runs its queries with no transaction, so a commit by another process between two of them mixes two states
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-25
---

**Summary:** `open_fresh` gives a read-write connection in autocommit, where each statement sees its own state of the WAL. `hydrate_from_conn` (`src/librarian/kg/hydrate.rs`) then reads the shared keys, the documents, the edges and the anchors in four statements, and `src/librarian/tools/context_derived.rs` (near :681) reads edges and documents in several. A refresh by another process between two statements gives new edges beside old documents.

**Who is hit:** the write-time checks and the shortlist of a box write (`load_kg_input`), and `context`. The reads that write nothing go through `IndexReads` and are fixed: [[2026-12-25-a-box-read-whose-index-is-current-when-it-starts-mixes-two]].

**Found by:** the review of that fix, 2026-12-25, by reading. The reviewer saw two counts on one WAL connection in a small SQLite replay; no wrong answer of codescout was reproduced.

**Fix direction:** `conn.unchecked_transaction()` around the reads, as `is_current` in `src/librarian/derived/reader.rs` does.
