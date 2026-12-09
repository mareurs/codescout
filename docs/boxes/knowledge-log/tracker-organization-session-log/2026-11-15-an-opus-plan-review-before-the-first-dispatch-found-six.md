---
kind: entry
status: done
title: An Opus plan review before the first dispatch found six Important defects, among them tests that could not fail
closed: 2026-11-15
created: 2026-11-15
entry_kind: win
status_since: 2026-11-15
archived: 2026-12-01
---

## W-6 — An Opus plan review before the first dispatch found six Important defects, among them tests that could not fail

**Valid:** dated 2026-11-15

**Observed:** Before the first dispatch of the collection hot view plan, an independent Opus reviewer read the plan against the code at `fddfe01f2` with the codescout tools open. It found 0 Critical and 6 Important issues, all folded into the plan before any task started: (1) the rank rule (R3) made the cap hide the oldest entries first, which are exactly the stale and long-parked revisit-due ones; (2) three Task 5 tests could pass with wrong code, because `table::rows` already sorts by `created` and every entry helper in the tree writes `status_since` equal to `created`; (3) `hot_view(tree, key)` was ambiguous on a tree with two nodes of one key and rendered `0 of 0 hot` for an archived collection; (4) the stale rule `status_since + n days < today` panics on `stale_after: 4294967295d`, which the parser accepts; (5) the exit-code contract the hook relies on had no test of the built binary and left the root-resolution failure at exit 1; (6) the `--json` shape, `HotReason::RevisitDue` as a struct variant, and the JSON failure text were not pinned. It also corrected two code facts (`key_as_str` was already `pub(super)`; a second `EntryRow` literal in a test).

**Pattern:** An Opus plan review with the code open before the first dispatch, plus a fixture rule it produced: set the two dates of a ranking test independently, so that the wrong order and the right order do not coincide.

**Counterfactual:** The cap would have hidden the stale entries it exists to surface; the order, cap and stale tests would have gone green against a sort by `created`; a readme with a huge `stale_after` would have crashed the session-start command; the hook would have met exit 2 with empty stdout under version skew with a doc that promised a reason. The whole-branch review later found the last one anyway (the doc was still false), which shows the plan review did not replace it.

**Rests on:** the review report of 2026-11-15 (read against `fddfe01f2`); the plan's § Self-review notes and § Outcome; the later whole-branch review (second occurrence of the pattern of [[knowledge-log-tracker-organization-session-log:W-5]]).

**Index row:** | W-6 | 2026-11-15 | high | an Opus plan review with the code open before the first dispatch, and ranking fixtures whose two dates are set independently | the cap would have hidden the stale entries, three tests would have passed against a sort by `created`, and a huge `stale_after` would have panicked the hook's command | validated |
