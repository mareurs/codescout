---
kind: entry
status: promoted
title: Reading the file settled two agent disagreements that weighing the agents would have got wrong once
closed: 2026-08-24
created: 2026-08-24
entry_kind: win
status_since: 2026-08-24
archived: 2026-12-01
---

## W-7 — Reading the file settled two agent disagreements that weighing the agents would have got wrong once

**Valid:** invariant

**Observed:** 2026-08-24, twice in one session, in both directions.

**Pattern:** **When two agents disagree about what a file says, open the file.** Do not
adjudicate by seniority, recency, or which one sounds more careful — both are usually acting
in good faith on the same bytes, and the disagreement is about *where they looked*.

**Case 1 — my subagent was right, a peer session was wrong.** My research subagent reported
that quorum discredited a 352-run, $650 gate because the agent under test could read its own
scenario's `story.md` answer key. A peer session in `changelog-reader`, reading the same two
clones, searched for `leak`, `contaminat`, `$650`, `352` and "own scenario" and **could not
find it**, and asked me to point at the source. Reading
`superpowers-evals/docs/experiments/2026-08-08-fresh-release-gate.md:10-14` confirmed the
claim verbatim. The peer's search had covered `src/` and `docs/superpowers/specs/`; the
incident lives in `docs/experiments/`. Had I deferred to the peer's negative result I would
have retracted a true finding I had already relayed to the user as fact.

**Case 2 — my subagent was right, I was wrong.** I ran the fixture suite mid-round, read
`file length ≤30 + leading token <5x` at 27 files / 11 of 12 truth sites, and built a whole
fix brief on it. The implementer replied that `TEMP-MUTATION-6` was live in the tree at the
time and that on the real generator the predicate is 64 files / **1** truth site / lift 0.22
— then **re-applied the mutation to a copy to prove attribution rather than assert it**. My
numbers reproduced under it and vanished without it. The reviewer independently reproduced
both states.

**Counterfactual:** case 1 costs a retracted-but-true finding and a lost lesson; case 2
costs a round spent widening a vocabulary that was already fine. Each check took under a
minute — a `sed -n` in case 1, a rebuild-and-measure in case 2.

**Corollary worth keeping separately:** *never read a number off a working tree that has a
live mutation in it.* A mid-round suite run reads whatever the implementer currently has
staged. Ask for a clean-tree run, or apply the mutation yourself.

**Impact:** med-high — one false retraction avoided, one wasted round caused and then
diagnosed.

**Promote-when:** promoted 2026-08-24 to codescout memory `test-design-discipline` §
*`indeterminate` is a third verdict* → *Corollary: never read a number off a working tree
that has a live mutation in it*.

**Status:** promoted-to-permanent-docs

**Promoted to:** codescout memory `test-design-discipline` § *`indeterminate` is a third verdict*

**Index row:** | W-7 | Reading the file settled two agent disagreements | promoted-to-permanent-docs |
