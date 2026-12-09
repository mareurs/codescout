---
kind: entry
status: done
title: I published between-arm claims at n=2; thickening to n=6 killed all three of them
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-29 — I published between-arm claims at n=2; thickening to n=6 killed all three of them

**Valid:** dated 2026-08-27

**Observed:** 2026-08-27. A published artifact and a committed `RESULTS.md` carried three
headline claims derived from **two runs per arm**. Twenty more runs ($7.28) falsified every one.

| claim at n=2 | at n=4-6 |
|---|---|
| Sonnet-plain reaches **exactly 1**, all four runs, zero spread | **2.00 / 2.25** — one run in each arm reached 5 |
| Hinted: **9 vs 5**, tools nearly double reach | **7.67 vs 6.67**, supports heavily overlapping |
| `CHASE_REQUIRED` **4/4 vs 0/4**, perfect separation, *the entire gap* | **3.17 vs 1.33** |

**The pattern in what died is exact and was predictable.** All three were claims about a
**difference between two tooled arms**. Every claim about a *large* effect survived untouched —
the floor (0.00, 4/4 runs), the prompt effect (~2 → ~7), and Opus supplying the sub-goal
unprompted (7.00/7.83 against 2.00/2.25, non-overlapping supports).

That is not luck. **A between-arm difference is structurally the smallest effect in any
comparative design**: it is what remains after the floor, the manipulation and the model have
each taken their share. So it is always the claim that needs the most runs — and it is
invariably the one the eval was built to make.

**Why n=2 looked sufficient at the time, which is the part worth remembering.** The numbers
were not noisy-looking. Sonnet-plain read `{1, 1}` and `{1, 1}` — *zero* spread, four runs
agreeing exactly. `CHASE_REQUIRED` read 0/4 twice against 4/4 twice — perfect, in the direction
the fixture predicted before any run. **A confirmed prediction at n=2 is still n=2**, and
apparent zero-variance from two draws is the least informative kind of agreement, not the most.
The support block printed `{1.0000 x2}` on every row and I read consistency where there was
only a small sample.

**What I should have done:** published the floor, the prompt effect and the model effect — all
robust at n=2 and all large — and withheld the tool comparison pending more runs. Instead the
tool comparison was the headline of both the artifact and the commit message.

**Cost:** a correction box at the top of `RESULTS.md`, a redeployed artifact, and a commit whose
subject line records that three of its predecessor's claims were wrong. Cheap in absolute terms
because it was caught internally, at the user's prompting, before anyone acted on it.

**Fix idea:** before publishing any comparative claim, sort the claims by effect size and draw a
line: large effects can go out at low n, between-arm differences cannot. State the n *next to
each claim*, not once in a caveats section — a caveat at the bottom does not travel with a
number that gets quoted.

**Severity:** high — the falsified claims were the eval's stated purpose, and they were
published, not merely believed.

**Status:** fixed-verified — all three corrected in `RESULTS.md` (correction box at the top
mapping each claim to its n=6 value) and in the artifact; `prompt-engineering:42c55fe`.

**Index row:** | F-29 | I published between-arm claims at n=2; thickening to n=6 killed all three of them | fixed-verified |
