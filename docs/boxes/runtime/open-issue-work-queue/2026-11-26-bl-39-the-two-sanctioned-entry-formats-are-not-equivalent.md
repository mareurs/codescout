---
kind: entry
status: done-archived
title: 'BL-39: the two sanctioned entry formats are not equivalent'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-39
**Task:** the two sanctioned entry formats are not equivalent — a params-rendered index defines no citable token, so 117 BL-N citations (incl. this queue's own) resolve to nothing
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token]]
**Next:** DONE 2026-08-18, ARCHIVED. All steps shipped: 0/1/2/3/5 as de4df2cd, f19d5296, 758b37dc, d3c1e6ed; step 4 as f04e4c17 (WIN), 0d101eb8 (BL), f5f602e6 (PV), 9703102c (A), c7bdfd22 (SD+GF+FND+T, 49 entries). Measured on the wire: doctor ledger_defines_nothing 10 -> 2, entry_without_definition 3 -> 1, dangling 548 -> 471, edges_added 44. All remaining doctor rows are outside codescout (researcher T, stefanini CR, provenance-subsystem's 42 uncited PV left undefined on purpose). The blocking peer file (docs/issues/2026-08-18-append-entry-body-writer-undeclared-in-artifact-schema.md) committed and was itself archived. Moved via artifact(move) 2026-08-18: id re-keyed [[2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token]] -> [[2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token]], 20 events + 15 links grafted. Re-pointed all 19 live citations (11 md across 9 files, 8 Rust doc comments across 5 files) in the same commit; archive/ and superseded files left alone per convention. Fast-forward path, no pending-master-SHA line needed.

### BL-39 — the two sanctioned entry formats are not equivalent
<!-- audit-doc-refs:ignore-refs `d34dfcd2cc718bd8` — these ids are the SUBJECT of the prose below, not citations: the sentence records that the id DIED. Repointing one rewrites its own claim into something true and meaningless, and there is no inline escape — `backticks` are scanned by design (extract.rs), so a named suppression is the only way to say "mentioned, not cited". -->

**done, archived** — a params-rendered index defines no citable token. All steps shipped, `doctor` verified (`ledger_defines_nothing` 10→2, `entry_without_definition` 3→1). The blocking peer file committed and was archived; the bug itself moved to `docs/issues/archive/2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token.md` (id re-keyed `d34dfcd2cc718bd8` → `9dc28c0860b214d9`), all live citations re-pointed in the same commit.


Shipping commits, which lived only in the queue table: `de4df2cd`, `f19d5296`, `758b37dc`, `d3c1e6ed`, with backfills `f04e4c17` / `0d101eb8` / `f5f602e6` / `9703102c` / `c7bdfd22`. The re-pointing above was **19 citations across 10 live files**, all in the same commit as the move.

*(Moved out of the queue table 2026-09-13; the rest of that cell duplicated this section and was not carried over.)*
