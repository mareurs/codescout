---
kind: entry
status: done
title: Scout the substrate even when the record says there is nothing to design — on one entry it was wrong 4 times out of 4
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-8 — Scout the substrate even when the record says there is nothing to design — on one entry it was wrong 4 times out of 4

**Observed:** 2026-08-19, implementing all three `doctor` checks proposed by [[capability-proposals:CAP-7]] in
`docs/trackers/capability-proposals.md`, scouting each one before writing code.

**Pattern:** a tracker entry's own account of the substrate is the part most likely to be
wrong, and being *told* it needs no verification is not evidence that it doesn't. **Scout
before designing, every time — including, especially, when the entry says the design is
settled.**

**The measurement, which is what makes this more than a restatement of reconnaissance.**
[[capability-proposals:CAP-7]] carried a `### Substrate check` section, written the same day by an author with the
code open. Four substrate claims were load-bearing enough to check before implementing.
**All four were wrong:**

| # | The entry said | Reality |
|---|---|---|
| 1 | check 3 is *"fully specified… nothing needs designing"* | `doctor` cannot reach the `[[project]]` list at all — `ctx.workspace` is a **different type with the same name** (`prompt-surface-compaction-session-log:F-6`) |
| 2 | *(implicitly)* a linked worktree is an edge case | The config is gitignored, so a worktree inherits main's — a decision, not an edge case, and one that would have shipped wrong-but-green |
| 3 | *"10 of **63** archived bug files"* | The archived corpus is **350**. The 63 was a subset quoted as a population |
| 4 | *(implicitly)* archived files are scannable for a fix SHA | Only **54** carry a structured pointer; the other 296 use prose naming *reproduction* commits and one explicitly exonerated suspect |

**Counterfactual, and it is not uniform across the four.** Two were merely expensive: #1
fails to compile, #3 mis-sizes an estimate. Two would have **shipped a confidently wrong
tool**:

- #2 would have produced a check that reports on the wrong config in five worktrees, green
  and silent.
- #4 is the worst. A hex sweep over prose would have emitted *"declared fix SHA `12707fe`
  no longer resolves"* about a commit whose own file says **"Refactor 12707fe is
  INNOCENT."** A diagnostic that libels an exonerated commit is worse than no diagnostic,
  because someone will act on it.

**Why the author was not careless.** This is the part worth carrying. [[capability-proposals:CAP-7]]'s substrate
check was written *by the same process that later found it wrong*, hours apart, with no
intervening change to the code. The claims were not guesses — they were readings of a
neighbouring artifact (the bug file, the earlier measurement) that were true **about that
artifact** and false about the substrate. A substrate claim decays the moment it is copied
out of the thing it describes; it is not a fact, it is a citation of one.

**Confirming data points:**

1. This session — 4 of 4, on one entry, in one day.
2. That entry's own augmentation prompt already said so: *"The `Substrate check` line in
   each entry is the load-bearing part… Re-verify it before acting on an entry; substrate
   moves and a stale check turns a proposal into a wrong instruction."* The prompt was
   right and the section it guards was wrong anyway — which is the argument for scouting as
   a **step**, not as a disposition.

**Impact:** high — two of the four would have shipped an incorrect diagnostic, and
diagnostics are believed.

**Promote-when:** a second entry (any tracker, any project) where ≥2 substrate claims fail
verification in one pass. At 2 datapoints, promote to `CLAUDE.md` alongside the
mutation-apply discipline as: *"A record's substrate claim is a citation, not a fact.
Re-derive it from the code before building on it, even when the record says it is
settled."* One entry is not yet a rate.

**Status:** validated — 4 datapoints within one entry, but only one entry; the
cross-entry claim is what the promotion criterion tests.

**Index row:** | W-8 | 2026-08-19 | high | Scout the substrate even when the record says the design is settled — a record's substrate claim is a citation, not a fact | [[capability-proposals:CAP-7]]'s substrate check was wrong 4 times out of 4; two of the four would have shipped a confidently wrong diagnostic, including one that would report "fix SHA `12707fe` no longer resolves" about a commit whose own file says "Refactor 12707fe is INNOCENT" | validated |
