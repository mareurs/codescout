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

**Open.** Structure debts of the timeline work, each small:

- `open_box` lists the repository twice for a decision box: once for the hot-view flags (`suspect_reasons`) and again in `box_decision_counts`. Both repeat the work of `judge_box_with`. Derive both from one `judge_box` result. `box_decision_counts` also lists the repository for a box that declares `decision` but holds none.
- `resolve_olds` (`src/memory/intent/decisions.rs`) builds its own `KeyIndex` and then `load_for_box` lists the repository again.
- The word of each status class is mapped twice (`resolve_olds` and `class_word` in open.rs). `"decision"` is spelled in five places. The `**Superseded by:**` label is a literal in `decisions.rs` and parsed through `SUPERSEDED_BY` in `timeline/load.rs`.
- `src/cli/boxes/timeline.rs` is 1,530 lines. Move `Judged`, `judge_box`, `suspect_reasons` and `box_decision_counts` into `src/cli/boxes/judge.rs`; `check.rs` and `cli::hot_view` import them.
- `src/librarian/lifecycle/anchor.rs` holds the hasher, the targets and `prepare`; a split into `anchor/prepare.rs` is open.

Cost today: about 122 ms per listing, cold. The SessionStart hook of a decision box lists once.
