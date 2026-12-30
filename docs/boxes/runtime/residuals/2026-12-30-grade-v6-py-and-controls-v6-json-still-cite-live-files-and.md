---
kind: entry
status: done
title: grade_v6.py and controls_v6.json still cite live files and are ungated
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `grader-controls-fixture` (`f2ae2bd25`): `scripts/evals/context-miner/grade_v6.py --controls scripts/evals/context-miner/controls_v6.json` is not yet wired into a gate test and already fails 3 of 28 controls on `experiments` because its controls still cite live files. Note: three live `quality/probes` entries pin the SHA-256 of `grade_v6.py` and `controls_v6.json`.

**Next step:** Decide how to handle the `quality/probes` SHA-256 pins, then point `grade_v6.py --controls` at `fixtures/` (with `MEMORY_ROOTS`) and gate it in `tests/test_context_miner_eval_harness.py`.

## Closed

Fixed in 8f1c7953b and f4024f276 (merged into experiments): grade_v6.py resolves controls against fixtures/, reads both memory roots, and is gated in tests/test_context_miner_eval_harness.py across both controls.json and controls_v6.json (20/20 harness tests, 59/59 non-equivalent mutations killed).
