---
kind: entry
status: done
title: Diff a tool's report against the baseline a document recorded — the deltas are the findings
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-6 — Diff a tool's report against the baseline a document recorded — the deltas are the findings
<!-- audit-doc-refs:ignore-refs `aeece182252e710d` — an artifact in a LINKED WORKTREE (a backend-kotlin plan), quoted as the observed subject of a `worktree_scoped_row` finding. A record of what doctor reported, not a pointer to follow; the id is correct for the tree it was seen in. -->


**Observed:** 2026-08-19, verifying that a newly-shipped `doctor` check (`f632e7ef`) was
live on the rebuilt binary after `/mcp` reconnect.

**Pattern:** when a diagnostic tool reports a *set* of counts and some document already
records an earlier run of the same tool, do not just read the field you came for.
**Diff the whole count vector against the recorded one, and account for every delta.**
The field you came to check is the one you already believe; the deltas are the only part
carrying information you do not have.

Concretely: [[capability-proposals:CAP-7]]'s substrate check had recorded a `by_check` vector from a run earlier
the same day. The verification run — whose only purpose was confirming `declared_roots`
appeared — differed in three entries:

| check | recorded | live |
|---|---:|---:|
| `frontmatter_id_mismatch` | 3 | **4** |
| `missing_file` | 2 | **1** |
| `worktree_scoped_row` | 2 | **3** |

Two of the three were one event. Artifact `aeece182252e710d` fired both new rows: a
backend-kotlin plan created that day in a *linked worktree*, whose
`worktree_scoped_row` detail carried `collision_with: "8dcbd4fcb9fd5ffc"` — **the same
value its frontmatter declared**. The shadow's id was correct; the check calling it *"a
move re-keys the row and this file kept the id it was moved away from"* was wrong.

**Counterfactual.** The verification I set out to run was `declared_roots` present, config
path named, `declared: 1, missing: 0` — and it passed. Stopping there was the natural end
of the task, and it would have read as a completely clean result. Three things would have
been missed:

1. `frontmatter_id_mismatch` conflates stale-after-move ids with live worktree shadows.
2. `fix=repair_frontmatter_id` filters only on `containing_root`, so it would **write to a
   file inside another session's active worktree** — while both sibling fixes
   (`reseat_worktree`, `prune_missing`) carry an active-registration guard and document
   why. The scope comment on the unguarded arm reasons carefully about cross-*repo* blast
   radius, measured from a real 207-file incident; the cross-*worktree* axis was never
   considered. One axis closed, one open, in the same function.
3. [[capability-proposals:CAP-8]]'s substrate check rests on *"the **3** that differ are the only artifacts carrying
   evidence of a prior identity"* — the figure its entire "invert stored-vs-derived ids"
   argument is built on. It is 4, and the population is contaminated, so the real figure is
   unknown until the check is fixed. That claim was written hours earlier and was already
   wrong.

Filed, fixed and archived the same day —
`docs/issues/archive/2026-08-19-repair-frontmatter-id-rewrites-files-in-registered-worktrees.md`,
`f772b8fe`.

**Why this is not just "read the whole output".** The deltas were legible *only* because a
prior run's vector had been written down. A count vector with nothing to compare it to
reads as a description of the world; the same vector against a baseline reads as a set of
events. That is the cheap part of this pattern — [[capability-proposals:CAP-7]]'s substrate check recorded its
`doctor` run in full rather than the one number it needed, and that decision is what made
this findable four hours later.

**Confirming data points:**

1. This session — three deltas, one live write-path defect, one falsified tracker claim.
2. [[knowledge-log-prompt-surface-compaction-session-log:W-3]] (same log) — the substrate question, one level down: *which tree produced this
   number*. This is the sequel: *what did the same tree say last time*.

**Impact:** high — a fix that writes into a concurrent session's working tree, found by a
verification step that had already succeeded at its stated purpose.

**Promote-when:** a second instance where diffing a tool's full report against a recorded
baseline surfaces something the targeted check did not. At 2 datapoints, promote to
CLAUDE.md as: *"When re-running a diagnostic a tracker has already recorded, diff the full
report against the recorded one and account for every delta before reading the field you
came for."* Pairs with the verify-open cadence, which is the same discipline over a slower
clock.

**Status:** validated — single datapoint, defect filed and tracker claim corrected in the
same pass. Awaiting the promotion criterion.

**Index row:** | W-6 | 2026-08-19 | high | Diff a tool's full report against the baseline a document recorded; account for every delta before reading the field you came for | Verification had already SUCCEEDED at its stated purpose — stopping there would have missed an unguarded write into a concurrent session's worktree, and left [[capability-proposals:CAP-8]]'s load-bearing "3 artifacts" figure standing while wrong | validated |
