---
kind: entry
status: done
title: A presence check cannot find a wrong-value defect — `grep -c SHA` scores an observation SHA as provenance
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-12 — A presence check cannot find a wrong-value defect — `grep -c SHA` scores an observation SHA as provenance

**Observed:** 2026-08-19, working `doctor`'s `terminal_status_with_caveat` findings after
archiving the `entry_without_definition` bug.

**Pattern:** After repairing a record-keeping defect in one file, sweep the corpus — and
choose the sweep predicate by **what it must distinguish**, not by what it must find. The
natural predicate for "does this record have a fix anchor?" is *does a SHA appear in it*.
That predicate is satisfied by the defect. Prefer a predicate that separates the good case
from the bad one: here, *does a `patch-id` appear*, since a patch-id is only ever written
deliberately as provenance, while a hex string has three other reasons to be in a bug file
(environment, sibling fix, quoted commit).

**Counterfactual:** The triggering record said its outstanding item was a *master-side SHA
after cherry-pick*. Two things were wrong with that, and the stated one was the lesser: the
practice had been retired, **and no fix SHA was ever written into the file at all**. Fixing
only that file would have left every other live terminal record unanchored.

**Corrected 2026-08-19, by the check this entry led to.** The figures above were themselves
produced by a presence check — `grep -c patch-id` — which scored two records as anchored on
prose mentions, one of them a bug file whose SUBJECT is patch-ids. Measured by the shipped
`terminal_status_without_fix_anchor` against the structured `- **SHA:**` form: **9** live
terminal records lack an anchor, and **8 of the 9** carry commit-like hashes with none
declared as the fix. (Its first run said *seven* — a parity bug in the check's own hash
heuristic, fixed in `fea7101e`. Three instruments, three answers, each one measuring
something adjacent to the question. See [[W-13]].) The misleading shape is the majority, not a sub-case — which inverts
what the finding's wording has to do. An entry warning against presence-checks, measured
with one, twice.

The cost is asymmetric and measured. Recovering an anchor is cheap while a distinctive
identifier exists — `1e7722a0` came back in one `git log -S 'anchor_indent'` — and the
guide's measurement of the fallback, subject-keyword search, is **2–153 ambiguous
candidates**. `experiments` is rebased after every ship, so every unanchored record is one
ship away from that fallback.

**Confirming data points:**

1. [[knowledge-log-prompt-surface-compaction-session-log:W-5]] (this log) — three bug files shared a defect; the repair belonged to the instruction
   surface, found only by sweeping.
2. [[knowledge-log-prompt-surface-compaction-session-log:W-9]] (this log) — retiring a rule orphaned three records; found by sweeping for text that
   forward-referenced the retired step.
3. This entry — one instance repaired, seven more found, and **the three worst were the ones
   a presence check would have marked healthy**. That third clause is what this entry adds:
   [[knowledge-log-prompt-surface-compaction-session-log:W-5]] and [[knowledge-log-prompt-surface-compaction-session-log:W-9]] are about remembering to sweep; this is about the sweep being able to see
   the defect at all.

**Impact:** med — no runtime effect. It decides whether a fix can be found later, which is
the whole purpose of the record.

**Promote-when:** a fourth instance where the obvious presence-predicate scores the defect
as healthy. At that point promote to CLAUDE.md next to the SHA + patch-id rule, phrased as:
*a sweep predicate must distinguish the good case from the bad one — if the defect satisfies
the predicate, the sweep reports a clean corpus.*

**Filed and shipped the same day**, `375225cc`:
`docs/issues/archive/2026-08-19-terminal-bug-file-with-no-recoverable-fix-anchor.md`
(`53e35aaefb9f7c71`). `terminal_status_without_fix_anchor` is report-only — recovering a fix
SHA is research, and a wrong anchor is worse than an absent one. Five mutations applied,
zero survivors.

**Status:** validated — three datapoints in this log, the third contributing a distinct
mechanism. Awaiting the promotion criterion.

**Index row:** | W-12 | 2026-08-19 | med | Choose a sweep predicate by what it must DISTINGUISH, not by what it must find — a presence check scores a wrong-value defect as healthy | `grep -c SHA` returns ≥1 for 7 of the 9 unanchored records — the hashes are environments and siblings, never the fix — and the `grep -c patch-id` used to measure THIS entry scored two more as anchored on prose mentions | validated |
