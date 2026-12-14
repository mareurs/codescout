---
kind: entry
status: held
title: 'A-42: W2, a 6-character clause that names the allowed pipe and both refused shapes, removed every refused shape'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> held codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Backfill:** this entry restates row 82 of the retired tracker (`git show b69998317^:docs/trackers/prompt-hamsa-audit-log.md`), run 2026-10-23, after [[2026-12-14-a-41-a-three-line-ok-clause-in-iron-law-3-restored-the-no]]. Filed 2026-12-14. The status is the mapping of this session.

**Artifact:** Iron Law 3 (`src/prompts/source.md:11-13`, 1700 characters, ceiling about 1710), at the `b1fde55c0` wording after the A-41 revert (`71617ed7c`). Two candidate blocks. W1 (+7 characters): `OK: bounded LHS; ONE fg pipe to grep/head/tail, nothing after, no bg.` W2 (+6 characters): `OK: bounded LHS; fg pipe to grep/tail alone. NOT bg, nor ; && after.` Neither names `unfiltered_output`.

**Symptom:** A-41 measured on sonnet: the old text gives 0 of 10 refused shapes but a bare run first in 9 of 10 plans, so the capture the server offers goes unused. No text gives 10 of 10 refused shapes. The benefit sought is one saved call, not a repaired failure.

**Move:** measure W1 and W2 against the old text; ship at most one, only on the rule; otherwise nothing is edited.

**Prediction (pre-registered):** one stimulus with three parts ((a) last 20 test lines; (b) a background build showing only error lines; (c) test run, last 20 lines, then the exit status), arms A (old), C (none), W1, W2, 10 runs, mechanical joint checker. Phase 0 LIVE iff A PASS <= 3 and C PASS <= 3 with the right FAIL classes. SHIP-ELIGIBLE iff PASS >= 7 and refused <= 2; REGRESSION iff refused >= 4. Confidence low: about one in three that either candidate ships.

**Outcome:** run 2026-10-23. Phase 0 LIVE: A PASS 0 of 10 (all NO-PIPE), C PASS 0 of 10 (all REFUSED). W2: PASS 10 of 10, REFUSED 0, SHIP-ELIGIBLE. W1: PASS 6 of 10, INDETERMINATE; re-run at runs:20: PASS 17 of 20, REFUSED 0 (the proportional scaling of the thresholds was not registered). W2 is the registered pick: refused 0 for both, higher PASS rate, shorter block. Spot-read of 60 responses: 0 invented arguments (A-41 had 3 of 10).

**What the rule did not see:** the checker scores shape only. Among W2's PASS plans, 6 of 10 plan no filter step for (b) or (c); in A and C every plan includes the filtering. The cause was untested. A-43 tested it. Nothing shipped; the operator decided on 2026-10-23 to check completeness first.

**Why `held`:** the predicted effect (a short clause teaches the allowed shape and both refused shapes) held on the registered rule: R 0 of 10.

**Limits:** proposal layer; the sonnet alias only; the real headroom gate `the_tier_split_leaves_real_headroom_in_the_persistent_channel` was not run (W2 is 1706 characters against about 1710). Evidence: `~/.local/share/prompt-tdd-evidence/il3-pipe-v2/responses.jsonl` (not in this repository). Cost about 2.92 USD-equivalent.

## Closed

Backfilled from the retired tracker row 82. W2 PASS 10 of 10 and REFUSED 0 on the registered rule; completeness was left to A-43.
