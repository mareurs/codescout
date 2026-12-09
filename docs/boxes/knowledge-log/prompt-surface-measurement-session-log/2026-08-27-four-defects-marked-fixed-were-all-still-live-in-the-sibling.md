---
kind: entry
status: done
title: Four defects marked fixed were all still live in the sibling eval — including F-1, whose code was still deleting evidence on every run
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-36 — Four defects marked fixed were all still live in the sibling eval — including F-1, whose code was still deleting evidence on every run

**Observed:** 2026-08-27, on "fix all" — sweeping the sibling eval for the
deny-list hole [[knowledge-log-prompt-surface-measurement-session-log:F-32]] had just found in `blast-radius`.

**Expected:** one defect to port.

**Got: four.** `hidden-info` — which `blast-radius` was modelled on, and which
several of these fixes were *originally derived from* — still carried every one:

| defect | ledger | state in hidden-info |
|---|---|---|
| deny-list missing `Monitor` | [[knowledge-log-prompt-surface-measurement-session-log:F-32]] | present, with the false justifying comment verbatim |
| output on tmpfs | [[knowledge-log-prompt-surface-measurement-session-log:F-31]] | `OUT=/tmp/hidden-pilot` |
| **recursive wipe of a fixed output path** | **[[knowledge-log-prompt-surface-measurement-session-log:F-1]]** | live, on the normal path, every invocation |
| arms keyed by log filename stem | [[knowledge-log-prompt-surface-measurement-session-log:F-24]] | present in `gates.py` |

[[knowledge-log-prompt-surface-measurement-session-log:F-1]] is the one that stings. Its own title is *"Fixed output path destroyed the
evidence for the headline figure"*, it is marked **`fixed`** in this ledger's
index, and the code that does exactly that was still running here — not on a
crash path, on the ordinary one. Every `hidden-info` pilot deleted the evidence
behind the previous one's published numbers.

**Root cause: every one of these was fixed at the INSTANCE, never at the class.**
Each was found in one scenario, fixed there, and closed. Nothing asked "where
else does this pattern live?" — and the answer was always "the sibling, which
shares most of the code and in one case the comment character-for-character."

**Why no test caught the shared ones.** Both scenarios had green suites. Each
pinned *its own copy* of the same wrong deny-list, so each suite confirmed the
scenario matched its own expectation, and neither could see that both
expectations were wrong. **A per-scenario test cannot detect a defect both
scenarios share** — the same shape, one level up, as the thing the floor arm
exists to catch ([[knowledge-log-prompt-surface-measurement-session-log:W-24]]): a control that agrees with everything around it detects
nothing.

**One defect I would have CREATED.** [[knowledge-log-prompt-surface-measurement-session-log:F-24]]'s stem-collision was *unreachable* in
`hidden-info` while the driver kept a single wiped directory — there was never
more than one round. Fixing [[knowledge-log-prompt-surface-measurement-session-log:F-1]] (timestamped rounds, nothing deleted) makes it
reachable. Porting the driver fix without the scorer guard alongside it would
have introduced the silent undercount rather than avoided it. Verified after
the fact against the rescued archive: `gates.py` now REFUSES its root, naming
`hidden-cs` in **three** logs. Un-guarded it would have kept one and reported a
full-looking `n=2`.

**Order of operations mattered.** Evidence was rescued to disk *before* touching
`run_pilot.sh` — the script being repaired was the script that would have
destroyed it. 184 files, verified readable and run-counted, and the rescued
round re-scores clean (12 runs, $4.30).

**What was NOT contaminated, checked rather than assumed:** no `notools` log
exists in any preserved `hidden-info` round — the floor arm appears never to have
been run, so there was no published floor claim to retract. And no `Monitor` /
`CronList` call appears anywhere in that evidence, so no tooled arm was affected
either. The hole was real and prophylactic here.

**Fix:** `prompt-engineering:ee73088` (patch-id `4e36dee3bee56832`) ports all
four. `prompt-engineering:109f35b` (patch-id `7f71d6ba9a0e36fb`) closes the
*class*: a cross-scenario parity test that fails when any two floors' deny-lists
diverge. It lives in `tests/` because `testpaths = ["tests"]`, so a bare
`pytest` collects it while collecting no scenario tests at all ([[knowledge-log-prompt-surface-measurement-session-log:F-13]]) —
divergence now fails the default run. Its scenario list is **derived by glob,
never enumerated**, since enumerating would reproduce this very bug. Verified by
mutation, not by being green: removing `Monitor` from one scenario's config
alone fails 5 tests and names each missing tool.

**Severity:** high — one live defect was actively deleting published evidence,
and three more were one sibling away from every fix that had been declared done.

**Status:** fixed-verified — 307 (hidden-info) + 379 (blast-radius) + 28
(parity) passing.

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-1]], [[knowledge-log-prompt-surface-measurement-session-log:F-24]], [[knowledge-log-prompt-surface-measurement-session-log:F-31]], [[knowledge-log-prompt-surface-measurement-session-log:F-32]] — this entry is the observation that all four
remained live in a sibling after being closed.

**Index row:** | F-36 | Four defects marked fixed were all still live in the sibling eval — including F-1, whose code was still deleting evidence every run | fixed-verified |
