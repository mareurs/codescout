---
kind: entry
status: done
title: 'BL-77: `body_snapshot_row_indices` cannot tell which table a row belongs to'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-77
**Bug:** [[2026-09-12-body-snapshot-row-indices-counts-rows-from-unrelated-tables]]
**Next:** DONE — `80f033c8`, patch-id `6081b6384928dca8bd4c1362e80c4582be066feb`. `snapshot_block_range` (range-returning sibling; `snapshot_block_last_line` now projects it) + `snapshot_rows_in_declared_block`, wired at `augmentation.rs:533`, `augmentation.rs:727`, `doctor.rs:4354`. Gate: fmt 0, clippy 0, lean 0, default 0 — 5901 passed; vacuity control `librarian::` 0 lean / 1855 default against `prompts::` 103 in both. Four regression tests, each verified by an observed red. CORRECTION carried over: `augmentation.rs:724` was never the id allocator; allocation reads `body_claimed_indices` and stays wide, so the narrowing cannot touch id assignment. FOLLOW-ON, bug [[2026-09-13-snapshot-stale-tests-row-presence-and-reports-a-content-claim]] (old id in the fenced block below), fixed the same day: `resync_snapshot_row`'s `bool` conflated "the body row is byte-identical to the render" with "could not check", so `snapshot_stale_note` inferred the opposite of the former from id presence and asserted it as fact. Now `SnapshotRow{Rewritten,AlreadyCurrent,Undetermined}` — and THIS WRITE is the live proof: `next` is not a rendered column, so the row cannot change, and a correct build must answer `row_already_current` with no `snapshot_stale`.
**Phase:** 2
**Status:** done
**Status note:** **done** 2026-09-14 — `80f033c8`, patch-id `6081b6384928dca8bd4c1362e80c4582be066feb`. The ruling was **discharged by deriving the population, not by deciding the fork**: the stored blocker said the two defaults "fail in opposite directions over the same 24 rows", and they differ on **zero** files — only a ledger that both passes `body_keeps_snapshot` and anchors ids in >1 table can tell them apart, and of 4 that pass the gate the single multi-table one already declares. Rejected default reds **6 pre-existing** tests, so it was never viable. Mutation per SITE found a real hole: 1 of 3 call sites was **silently revertible** (14 tests green), closed by a test asserting on *which message* the advisory names. → `bug-fix-session-log:F-138`
**Task:** `body_snapshot_row_indices` counts a pipe-anchored `PREFIX-N` row from ANY table as a snapshot row — the 2026-08-28 headings-vs-rows narrowing holding one level over, so a real lag can be masked by rows outside the snapshot block

### BL-77 — `body_snapshot_row_indices` cannot tell which table a row belongs to

**Valid:** conditional — `body_snapshot_row_indices` can tell a snapshot row from a row in an unrelated table

Found while measuring [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]]'s option 2, not by a failing check — which is the point of recording it. `body_snapshot_row_indices` runs `(?m)^\|[ \t]*[\`*\[]*{prefix}-(\d+)\b` over the **whole body**, so every pipe-anchored id counts regardless of which table it sits in. Markdown gives a table no name, and the augmentation records no snapshot-block boundary, so two tables sharing one row grammar are mutually indistinguishable.

**Latent today, and the entry says so rather than claiming a catch.** On this queue: 87 row-anchored lines, 76 distinct ids, coverage 100% either way. The 11 extras ([[2026-11-26-bl-1-json-path-add-a-segment-wildcard-arm-so-the-overflow:BL-1]], [[2026-11-26-bl-2-grep-stop-printing-a-self-refuting-showing-n-of-n-when:BL-2]], [[2026-11-26-bl-20-params-merge-patch-wipes-entry-arrays-wholesale:BL-20]], [[2026-11-26-bl-21-edit-file-s-replace-all-and-batch-paths-write-managed:BL-21]], [[2026-11-26-bl-22-reindex-re-keys-moved-artifacts-and-cascade-deletes:BL-22]], [[2026-11-26-bl-26-get-guide-librarian-runtime-said-a-move-preserves-the:BL-26]], [[2026-11-26-bl-27-update-entry-s-entry-param-guard-only-fires-when:BL-27]], [[2026-11-26-bl-31-grep-cap-grouped-s-file-diversity-round-robin-is:BL-31]], [[2026-11-26-bl-33-the-librarian-guard-keys-on-yaml-quoting-leaving:BL-33]], [[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]], [[2026-11-26-bl-43-complete-bl-41-s-coverage-an-undeclared-undefined:BL-43]]) sit at lines 2020–2279 in two-column prose tables. Nothing is currently misreported.

**The reachable harm is the false negative.** `snapshot_missing` is `claimed.difference(in_body)` over the union of every matching row, so rows outside the snapshot block **fill holes the block leaves**. That is verbatim the `prompt-hamsa-audit-log` failure the 2026-08-28 narrowing was written to eliminate — *"the headings filled the holes the rows left. A real lag reported as health"* — reachable again through a different door, because the input was narrowed from *headings and rows* to *rows* and never to *rows of the snapshot table*.

Blocks [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]]'s third option: defaulting `index_after_line` to the last snapshot row needs to know which rows are snapshot rows. The two wants share one primitive — a recorded block boundary — which is why they are sequenced together rather than fixed apart.

**Id that the text above mentions as dead:**

```
2459a3965d98170b
```
