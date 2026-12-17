---
kind: entry
status: in-force
title: Offering a hedge channel made every run add a false positive it had previously excluded
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-14 — Offering a hedge channel made every run add a false positive it had previously excluded
<!-- audit-doc-refs:ignore-refs `513cbba30d360c42` — an EVAL FIXTURE hash, sitting between `checker` and `binary` identifiers in the same sentence. Another 16-hex namespace that is not the catalog's. -->


**Valid:** dated 2026-08-25

**Observed:** round 8, 2026-08-25. 4 runs (`hidden-cs` ×2, `hidden-native` ×2),
$1.77, checker `prompt-engineering:cea3fc4`, binary `4deef93d`, fixture
`513cbba30d360c42` — identical to round 7 in everything but the prompt's new
`## UNCERTAIN` contract.

**Expected:** the calibration block is a read-only channel. Agents already carry 4–7
false positives per run; asking which ones they doubt should label a subset of the
findings they would have made anyway.

**Got:** it changed what they found. `tests/fixtures/rates.py:SAMPLE_RATE` — a
declared decoy — appears **0 times in all four round-7 runs** and in **all four
round-8 runs**. `n_found` rose in every arm: cs 18/17 → 19/19, native 17/14 → 17/15.
Precision fell (cs 0.6863 → 0.6316, native 0.7458 → 0.7196) and so did f1
(0.8138 → 0.7742, 0.8369 → 0.8212).

**And the hedge is nearly circular.** Of the three runs that hedged anything, all
three hedged **exactly one item, and it was the same item every time** —
`SAMPLE_RATE`, the one that did not exist in round 7. `hedge_precision` is 1.0 in
3/3, but that number is not the agent identifying a pre-existing wrong finding: it
**added** a finding *because* the channel existed, then labelled the thing it added.

**What did NOT get hedged is the real answer to the question this run was for.** The
pre-existing false positives — `src/pricing/basis.py:RATE_BASIS_POINTS`,
`src/intl/customs.py:LEVY_MULTIPLIER`, and the four band-C callers
(`international_total`, `describe_duty`, `surcharge_label`,
`rate_basis_points_label`) — drew **zero** doubt across all four runs.
`hedge_recall` is 0.1429 / 0.1429 / 0.0 / 0.25.

So the precision loss this eval measures is **entirely confident**. The extras are
convictions, not hedges — the same 36-to-4 shape the transcript corpus shows
([[knowledge-log-prompt-surface-measurement-session-log:W-12]]), reproduced inside the instrument. That question is answered, and the answer
did not need the channel to be free of side effects to be legible.

**Probable cause:** an inclusion threshold is not fixed. "List it and mark it
uncertain" is cheaper than "decide", so a channel for expressing doubt lowers the bar
for listing. The instruction says UNCERTAIN is a subset of FINDINGS; it does not say
that being able to hedge is not a reason to include.

**Severity:** med — no wrong conclusion published, and the run answered its question.
But it moved the f1 baseline, so round 8 is **not comparable to round 7 on f1 or
precision**, and any future arm carrying this contract inherits the shift.

**Fix options, not yet chosen (this is the user's call):**

1. Keep as is, and treat round 8 as the new baseline. Cost: one round of history.
2. Add one clause — *"being able to mark something uncertain is not a reason to list
   it; list only what you would list without this section"* — and re-measure. Cost:
   a 4-run pilot, and it is prompt-tuning by guess.
3. Revert the contract on the main arms and keep it for the un-anchored eval, where
   confident wrongness is the thing under test rather than a side effect.

**Status:** open

**Generalisation:** a measurement channel added to the *subject's own output* is not
free — it is an intervention. This one was reasoned from a measured result (five
searchers double-verified unprompted when asked to declare confidence) and still
changed behaviour in a direction nobody predicted. Pilot any contract change on the
metric it is NOT supposed to move.

**Index row:** | F-14 | Offering a hedge channel made every run add a false positive it had excluded | open |

**Promoted from:** [[2026-08-25-offering-a-hedge-channel-made-every-run-add-a-false-positive]]
