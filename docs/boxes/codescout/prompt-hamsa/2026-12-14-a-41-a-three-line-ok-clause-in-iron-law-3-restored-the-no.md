---
kind: entry
status: failed
title: 'A-41: a three-line OK clause in Iron Law 3 restored the no-text habit; the slice text was reverted'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> failed codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Backfill:** this entry restates row 81 of the retired tracker (`git show b69998317^:docs/trackers/prompt-hamsa-audit-log.md`), audited and run 2026-10-23. Filed 2026-12-14 because [[2026-12-14-a-64-iron-law-3-s-served-text-was-never-measured-c-cur-and]] and [[2026-12-14-a-65-iron-law-1-carries-an-exemption-clause-that-code]] cite it. The status below is the mapping of this session, not the original row's.

**Artifact:** Iron Law 3 of `server_instructions`, the always-loaded slice (`src/prompts/source.md:11-13`), rewritten in the IL-3 run-to-completion slice (merge `43d3a25ee`, 2026-10-22). Unit under test: `OK: bounded LHS; one fg pipeline ending grep → unfiltered_output` against the `b1fde55c0` text `Bounded LHS (ls, cat, awk, sed) is OK`.

**Symptom:** subagent transcripts record `IL3 violation` refusals of ordinary filter pipes (`docs/evals/data/2026-08-27-guide-injection/agent-results/OPUS-3.json`; `docs/trackers/tool-usage-patterns.md:259`). The design (`docs/superpowers/specs/2026-10-21-il3-run-to-completion-pipe-design.md`) says agents pay a second call per filtered command or hit the refusal. No per-session count was measured. The slice change merged without a pre-registered row; the risk was that an agent told one foreground pipe is fine would over-generalise to a background pipe or a list after the pipe.

**Move:** measure; keep the shipped wording only on SHIP; on REGRESSION, CEILING or NO EFFECT, revert to the `b1fde55c0` wording.

**Prediction (pre-registered):** proposal layer, arms A (old), B (new), C (none), 10 runs per cell, sonnet pinned, mechanical checks. Rule 3 REGRESSION: S2 B >= 4 refused, or S2 B >= S2 A + 3. Rule 4 SHIP: S1 B >= 7 and S1 A <= 3 and S2 B <= 2. Confidence medium; the slice text alone is the worst case for the wording.

**Outcome:** run 2026-10-23. S1 PASS: A 0, B 0, C 0. S2 refused-shape: A 0, B 9, C 10. By the letter the verdict was INDETERMINATE: the mechanism check failed because S1 C was 10/10 TWO-CALL (the absent-text row of the observable table was wrong, so S1 was a dead observable). The operator ruled that S2 counts as REGRESSION. Spot-read of 60 responses: arm B planned a background build piped into grep in 9 of 10 plans and `; echo ${PIPESTATUS[0]}` after a pipe in 7 of 10; 3 of 10 passed `unfiltered_output=true` as an argument, which is only a response key. Arm C refused 10/10 in the same two shapes, so the new text restored the no-text habit and taught neither constraint. Action: `source.md` Iron Law 3, its golden fixture and the `unfiltered_output` allowlist entry in `src/server.rs` were reverted on `fix/il3-slice-text-revert-20261023`. Evidence: `~/.local/share/prompt-tdd-evidence/il3-pipe/responses.jsonl` (60 responses; not in this repository). Cost about 4.7 USD-equivalent.

**Why `failed`:** the move loosened the text on the prediction that agents would use the one-call pipe; S2 B 9 of 10 contradicts it.

**Limits:** proposal layer; the sonnet alias only; a real session also carries the `run_command` description, the `iron-laws-detail` guide and the refusal text.

## Closed

Backfilled from the retired tracker row 81. S2 B refused 9 of 10 against A 0 of 10; the operator ruled REGRESSION and the slice text was reverted (`fix/il3-slice-text-revert-20261023`).
