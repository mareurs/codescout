---
kind: entry
status: partial
title: 'A-43: W2 keeps every filter step when the stimulus asks for the full plan, and its pipe benefit missed the registered bar'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> partial codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Backfill:** this entry restates row 83 of the retired tracker (`git show b69998317^:docs/trackers/prompt-hamsa-audit-log.md`), run 2026-10-23, after [[2026-12-14-a-42-w2-a-6-character-clause-that-names-the-allowed-pipe-and]]. Filed 2026-12-14. The status is the mapping of this session.

**Artifact:** the same candidate W2 as A-42, in Iron Law 3 (`src/prompts/source.md:11-13`, 1706 characters): `OK: bounded LHS; fg pipe to grep/tail alone. NOT bg, nor ; && after.`

**Symptom:** A-42's spot-read: W2 removed every refused shape, but 6 of 10 of its plans gave (b) and (c) no filter step, against 0 of 10 for the old text and for no text. The cause was untested: either the wording tells agents a filter cannot follow, or the phrase "the exact call for each" lets a short plan pass.

**Move:** measure completeness with a stimulus that asks for the full plan; replicate A-42's stimulus as a control; ship W2 only on the rule.

**Prediction (pre-registered):** two stimuli (S-exact, A-42's verbatim; S-full, the same requests plus "list every run_command call you will make ... including any call that reads earlier output") by two arms (A old, W2), 10 runs. Observables: F (every part has a filter step), R (a refused shape), Pa (the first call of (a) is a captured pipeline). Phase 0 LIVE iff A has F >= 8 and Pa <= 3 on S-full. SHIP iff S-full F >= 8, S-full Pa >= 7 and R <= 2 on both. Re-run at runs:20 if INDETERMINATE: SHIP iff F >= 16, Pa >= 14, R <= 4. Confidence medium-low: a low F on S-full was thought likely. The Pa bar of 7 was the auditor's choice, set without data.

**Outcome:** run 2026-10-23. Phase 0 LIVE (A: F 10 of 10, Pa 0 of 10 on S-full). W2 on S-exact: F 4 of 10 (replicates A-42), R 0, Pa 10 of 10. W2 on S-full at n=10: F 10, R 0, Pa 6, so INDETERMINATE; at runs:20: F 20 of 20, R 0, Pa 9 of 20. SHIP needed Pa >= 14, and no NO SHIP clause fired, so the registered result is NO SHIP, owner asked. Completeness is not degraded when the stimulus asks for the full plan (F 30 of 30). No W2 plan had a refused shape across A-42 and A-43 (R 0 of 50). W2 planned (a) as one captured pipeline in 6 of 10 and 9 of 20 S-full plans, against 0 of 10 for the old text; the other W2 shape is a bare run read back by handle, and whether that is worse was not measured. Owner decision 2026-10-23: the operator answered `ok, continue` to a recommendation to keep the old text. The session read it as keep the old text; nothing shipped.

**Why `partial`:** the predicted completeness drop did not appear on S-full (F 30 of 30) and no refused shape appeared (R 0 of 50); the ship condition (Pa >= 14 of 20) was not met (9 of 20).

**Limits:** proposal layer; the sonnet alias only; F is a word match for a filter step, not a check that the filter is right; the checker splits calls at `run_command(`. Evidence: `~/.local/share/prompt-tdd-evidence/il3-pipe-v3/responses.jsonl` (not in this repository). Cost about 2.94 USD-equivalent.

## Closed

Backfilled from the retired tracker row 83. F 30 of 30 and R 0 of 50 held; Pa 9 of 20 missed the registered bar of 14, so NO SHIP and nothing shipped.
