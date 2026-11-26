---
kind: entry
status: done
title: 'Deferred minors of the judge-anchored-kinds work (632b8dda5..66fe3ff31): test gaps, wording, a duplicated dispatch'
closed: 2026-11-26
created: 2026-11-26
direction: box
entry_kind: residual
log:
- '2026-11-26 open created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
source: judge anchored kinds, final review
status_since: 2026-11-26
---

**What is open.** The judge-anchored-kinds work (plan `docs/superpowers/plans/2026-11-26-judge-anchored-kinds.md`, commits d1e2e66b8, e5ee0d5a6, 0e0a41b02, 285752054, 8dbfe4c83, 66fe3ff31) passed its Opus review with no Critical finding. The one Important finding (no test for the hot-view deferred arm) is fixed in 66fe3ff31. These minors are deferred. This work builds the judging that the entry [[2026-11-25-deferred-minors-of-the-reaffirm-and-shared-anchor-fixes]] names as unbuilt.

- **Root-view test cannot fail.** The `--at` half of `the_root_decisions_view_and_decisions_at_list_no_law` (`tests/cli_box.rs`) passes even if `decisions()` passed the judged kinds to `box_views` for `--at`, because `judge::in_force_at` is already decision-only. Drop that half, or say that `in_force_at` is the real guard.
- **Spec and JSON disagree.** The spec says the root `decisions` JSON is "the same as before", but `decisions_json` adds `"kind": "decision"` to every entry, root view included. The change only adds a field. Correct the spec line or drop the field from the root view.
- **Doc comments still say "decision".** `src/cli/boxes/timeline.rs`: `Held`, `BoxView`, `Line`, `decisions_text`, `Judged`, `judge_box`, `suspect_reasons`. `src/librarian/lifecycle/hot_view.rs` (doc of `hot_view`: "an entry that is not a decision ... is not in the map"). `src/cli/boxes/check.rs`: the comment above `judge_box` and the finding "the decisions of this box were not judged". The heading `suspect decisions (N):` and the count line `decisions:` are accepted known limits of the spec.
- **A finding names a kind the box does not judge.** `judged_kind_problems` (`check.rs`) joins `schema.judged_kinds` in the no-ending-status finding. For `judged_kinds: [note]`, `anchored_kinds: [law]` and statuses without `superseded` or `dropped`, `check` prints two findings and the second says "the box judges note". Join `schema.judged()` and skip the line when it is empty.
- **The kind dispatch is written twice.** `if decision { assess } else { assess_anchors }` and the supersession-note gating appear in `reports` and in `judge_box_with` (`timeline.rs`). One helper such as `judge_held(set, held, hash) -> State` plus one gated `live_supersessions` would keep the two consumers from drifting.
- **Two test gaps.** No new test covers a law whose anchor target is deleted (the `is gone` reason; only `anchor_reasons_names_a_changed_and_a_gone_anchor...` and a live run cover it). `a_collection_readme_keeps_entry_cap_and_anchored_kinds` (`src/librarian/lifecycle/collection/tests.rs`) does not round-trip `judged_kinds` through `collection_readme`.

**What would close it.** One small pass over those files: the two wording fixes, the helper, the three tests, and one spec line.

**Also for the operator.** The first run on this repository flags 7 laws as suspect (`box laws decisions`). Whole-file anchors such as `src/cli/boxes/files.rs` flag on any edit. Whether to `reaffirm` them or rebind them is a data decision, not a code defect.

## Closed

All six minors are done in c55501d69. The `--at` half of the root-view test now says that `judge::in_force_at` is its real guard. The spec line on the root JSON says the field `kind` is added. The doc comments and the not-judged finding say entry. `judged_kind_problems` joins `judged()`, so a box that judges no kind gets one finding, not two (RED first). `judge_held` and `live_supersessions` replace the dispatch that `reports` and `judge_box_with` each wrote. A law whose anchor target is gone has a test, and `judged_kinds` is in the collection readme round trip. The last two tests pin existing behaviour: they passed when written and were not watched red.
