---
kind: entry
status: open
title: The timeline code judges a box twice per open view and spells the same rules in several places
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** Structure debts of the timeline work, each small. Done in `d916a63bc` (2026-11-27): the open view lists the repository once (`open_box` calls `judge_box` once and derives the hot-view flags with `reasons_of` and the counts with `decision_counts`; a box that holds no judged entry lists nothing; a box whose decisions have all ended still counts `(0, 0)`); `Judged`, `judge_box`, `suspect_reasons` and the counts live in `src/cli/boxes/judge.rs`; `StatusClass::word` replaces the two hand-written maps; the kind literal `decision` in `decisions.rs`, `lifecycle_anchors.rs`, `root.rs` and `timeline/mod.rs` reads `load::DECISION_KIND`.

Still open:

- `resolve_olds` (`src/memory/intent/decisions.rs`) builds its own `KeyIndex` and then `load_for_box` lists the repository again.
- The `**Superseded by:**` label is a literal in `decisions.rs` and parsed through `SUPERSEDED_BY` in `timeline/load.rs`.
- `src/librarian/lifecycle/anchor.rs` holds the hasher, the targets and `prepare`; a split into `anchor/prepare.rs` is open.
- The test fixtures of `judge_box_with` still sit in `src/cli/boxes/timeline.rs`; they move to `judge.rs` with a shared fixture module when `timeline.rs` is split further.

Cost today: about 122 ms per listing, cold; the open view of a decision box now pays one listing.
