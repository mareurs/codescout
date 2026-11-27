---
kind: entry
status: done
title: The timeline code judges a box twice per open view and spells the same rules in several places
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-27
---

**Open.** Structure debts of the timeline work, each small. Done in `d916a63bc` (2026-11-27): the open view lists the repository once (`open_box` calls `judge_box` once and derives the hot-view flags with `reasons_of` and the counts with `decision_counts`; a box that holds no judged entry lists nothing; a box whose decisions have all ended still counts `(0, 0)`); `Judged`, `judge_box`, `suspect_reasons` and the counts live in `src/cli/boxes/judge.rs`; `StatusClass::word` replaces the two hand-written maps; the kind literal `decision` in `decisions.rs`, `lifecycle_anchors.rs`, `root.rs` and `timeline/mod.rs` reads `load::DECISION_KIND`.

Still open:

- `resolve_olds` (`src/memory/intent/decisions.rs`) builds its own `KeyIndex` and then `load_for_box` lists the repository again.
- The `**Superseded by:**` label is a literal in `decisions.rs` and parsed through `SUPERSEDED_BY` in `timeline/load.rs`.
- `src/librarian/lifecycle/anchor.rs` holds the hasher, the targets and `prepare`; a split into `anchor/prepare.rs` is open.
- The test fixtures of `judge_box_with` still sit in `src/cli/boxes/timeline.rs`; they move to `judge.rs` with a shared fixture module when `timeline.rs` is split further.

Cost today: about 122 ms per listing, cold; the open view of a decision box now pays one listing.

## Closed

Done 2026-11-27 on `experiments`, plan `docs/superpowers/plans/2026-11-27-timeline-structure-debts.md`; gate green (14506 rust tests, 2825 python). The four open bullets are paid, each with no change of behavior:

- `resolve_olds` lists the repository once: `load_for_box_in` (was the private `load_with`) takes the list (`6f0410c49`).
- The `Superseded by` line is written by `superseded_by_line` in `timeline/load.rs`, from the constant the loader parses (`00d8f2261`).
- `src/librarian/lifecycle/anchor.rs` is split: `anchor/mod.rs` holds the hasher and the targets, `anchor/prepare.rs` holds `prepare` and `PrepareError`, re-exported at the old path (`d0dc5aef3`, citations repointed in `1a0e38cba`). The bullet above that said `anchor.rs` holds `prepare` describes the file before the split.
- The eight `judge_box_with` tests (two more than the entry counted: three read it through `counts_of_box`) live in `src/cli/boxes/judge.rs`; the helpers they share with `timeline.rs` are in `judge_fixtures.rs` (`da2e8aaf2`). Lib test count unchanged at 13449.

An Opus review of the branch found no Critical or Important defect. Three minors stay: `docs/boxes/runtime/residuals/2026-11-22-small-defects-in-the-anchor-and-timeline-verbs-found-by-the.md:16` now reads a bare `mod.rs` and should read `anchor/mod.rs`; `anchor/mod.rs` has no blank line before `mod tests`; the new `superseded_by_line` test compares labels case-insensitively, so the exact bytes are pinned by the `decisions.rs` tests only.
