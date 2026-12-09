---
kind: entry
status: done
title: '`gates_blast.py` keys arms by log filename stem, so a second pilot round silently overwrites the first'
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-24 — `gates_blast.py` keys arms by log filename stem, so a second pilot round silently overwrites the first

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, Task 9 Step 1, writing the pilot driver. Deciding the log
directory layout, so I read how the gates actually discover logs rather than assuming.

**Expected:** `gates_blast.py --logs <dir>` reads the logs under `<dir>` and scores them.

**Got:** `gates_blast.py:377-378` is `for log in sorted(root.rglob("*.log")): arms[log.stem]
= summarise(parse_log(log))`. Two facts compose badly:

- `rglob` is **recursive**, so it descends into every round directory beneath `--logs`.
- `arms[log.stem]` is a **plain dict assignment keyed by filename stem**, and
  `run_arms.py:98` names every log `f"{arm}.log"`. So the stem is the arm name and is
  identical across rounds.

Therefore, pointed at a parent holding two rounds, the gates silently keep **one file per
arm** — whichever `sorted()` yields last — and drop the rest. No warning, no error.

**Why it is not caught by the existing guard:** `--expect` (default 2) exists precisely to
catch a truncated denominator — "a shortfall means runs died before logging". But the
surviving file is a *complete* round, so `n == 2` and the shortfall check passes. The row
reads full and correct while describing one round of two.

**Why it matters here specifically:** the plan's own Task 9 Step 5 is
`gates_blast.py --logs /tmp/blast-pilot` — the **parent**, and also the module's default
(`gates_blast.py:369`). Step 3 is explicitly a stop-and-fix-and-re-run gate, so a second
round into the same parent is the *expected* path, not an edge case. Following the plan
literally after one re-run scores half the evidence and looks fine doing it.

This is the third instance of this eval's signature failure mode: an instrument fault that
surfaces as a plausible number rather than an error. See [[knowledge-log-prompt-surface-measurement-session-log:W-18]] and the ledger's "How to read
the pilot without being fooled".

**Mitigated, not fixed** (`prompt-engineering:93da2a7`): `run_pilot.sh` gives every
invocation its own timestamped round directory, never deletes one ([[knowledge-log-prompt-surface-measurement-session-log:F-1]]), and prints the
exact stamped `--logs` path to score. So the driver's happy path is safe. The residual risk
is anyone invoking `gates_blast.py` with its default or a parent path by hand.

**Fix idea:** make it structurally impossible rather than documented — collect logs into a
list first and **refuse** (exit 2) on a duplicate stem, naming the colliding paths and
telling the operator to pass a single round dir. Same shape as Task 7's ruling: the safe
direction is losing a result loudly, never manufacturing a complete-looking one. Deliberately
NOT done mid-pilot: the user authorised Step 3 only, and changing the scorer between writing
the driver and reading the first numbers would mean the gates that scored round 1 are not the
gates that were reviewed.

**Severity:** med — cannot corrupt a single-round score, which is what Step 3 produces; can
silently halve the evidence for any multi-round reading, which is what Steps 3-and-re-run and
Step 5 are.

**Fixed:** `prompt-engineering:01e2298`. `gates_blast.py` collects the rglob into a list, groups
by stem, and **REFUSES (exit 2) naming every colliding path** rather than guessing which round
was meant — same direction as the verdict allow-list: losing a result loudly beats reporting
half the evidence as if it were all of it.

Verified live against the real `/tmp/blast-pilot`, which by then held **five** colliding stems,
`blast-pos-cs` across **three** files (pre-fix round, post-fix round, hand-assembled combined
set). Before the fix it would have silently scored whichever sorted last.

Three tests — two rounds refuse and name both directories and print no gates table; one round
with unique stems still scores (without which the refusal could be unconditional and every
other test would still pass); and the collision is keyed by **stem**, not full path, since
rounds are separate directories by construction and path-keying would make the guard inert for
the only case that produces it. Two mutations, both killed.

**Status:** fixed-verified — driver mitigation retained, scorer now refuses.

**Index row:** | F-24 | `gates_blast.py` keys arms by log filename stem, so a second pilot round silently overwrites the first | fixed-verified |
