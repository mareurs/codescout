---
kind: entry
status: done
title: A whole-branch Opus review after ten task reviews found the two cross-task defects the task reviews could not see
closed: 2026-11-14
created: 2026-11-14
entry_kind: win
status_since: 2026-11-14
archived: 2026-12-01
---

## W-5 — A whole-branch Opus review after ten task reviews found the two cross-task defects the task reviews could not see

**Valid:** dated 2026-11-14

**Pattern:** After the last task review, one Opus reviewer read the whole branch (21 commits) with the ledger's deferred Minors and the plan's Review Focus. It found two Important issues. Each one lives across tasks, so no task-scoped review could see it.

- [[test-escape-hardening:I-1]]: a main-checkout session that updates an entry (or reads a collection table) whose catalog row sits in a nested worktree (`<main>/.worktrees/x/docs/trackers/...`) made the relative path from the first containing root, `place()` returned None, and the update took the generic path silently. It combined Task 9's route with Task 10's route and the write door's `door_root`.
- [[test-escape-hardening:I-2]]: `patch={extra:{}, body_edits:[…]}` on an entry was refused as an empty update. The same patch worked before Task 9. The reviewer also triaged the 30 deferred Minors into fix and park, and ruled on the one the controller flagged.

**Counterfactual:** without the whole-branch pass, [[test-escape-hardening:I-1]] would have shipped as a silent skip of the lifecycle route. It becomes live as soon as Plan D creates entries in worktrees. [[test-escape-hardening:I-2]] would have shipped as a regression for entries: an agent sending an empty `extra` would lose its body edit and read a false message. The fix wave (6 commits, one scoped re-review) cost about 40 minutes.

**Rests on:** the final review report and the re-review report, both read on 2026-11-14; the fix wave commits `d37c2756b`..`fedc27ccc`.

**Index row:** | W-5 | 2026-11-14 | med | a whole-branch Opus review after ten task reviews, with the deferred Minors and the Review Focus in the brief | [[test-escape-hardening:I-1]] would have shipped as a silent skip of the lifecycle route for nested-worktree rows, and [[test-escape-hardening:I-2]] as a lost body edit on `extra:{}` | validated |
