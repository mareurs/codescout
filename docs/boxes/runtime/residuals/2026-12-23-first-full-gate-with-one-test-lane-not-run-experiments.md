---
kind: entry
status: done
title: 'First full gate with one test lane not run (experiments 7bd491696): time saving unmeasured, clippy not run on the prompts test change. Run ./scripts/gate.sh before the next rb.sh'
closed: 2026-12-24
created: 2026-12-23
entry_kind: residual
log:
- '2026-12-23 open created codescout:ec143b08-70b0-4153-b695-b2c4f068683d'
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

**Promoted from:** scratch box of session ec143b08-70b0-4153-b695-b2c4f068683d, entry 2026-12-23-first-full-gate-with-one-test-lane-not-run-experiments

## Closed

Full `./scripts/gate.sh` ran green on `experiments` @ `b2c13cef9a95d98d402c96b091a42cc24324aa37` (`python3 -I scripts/gate_runs.py --last-green`, clean tracked tree, including `95d10eb32f3328a7baa5fa0205a09f7cbaf8bb99` / patch-id `bc20e3bc6fc9e9cafc57e40da5a304e044ec546d`):
- `GATE EXITS -> FMT=0 CLIPPY=0 DEFAULT=0 PYTHON_LIGHT=0 FMT_STATE=passed`
- `GATE SECONDS -> TOTAL=1529 PYTHON=293 FMT=10 CLIPPY=406 DEFAULT=1113` (warm slot/sccache; `15,054/15,054` nextest + doctests + `3,508` Python light tests passed, vs `2,576 s` on the prior two-lane run).
- `cargo check --release --features server-stack` also passed (`exit 0`).
- Also fixed 6 spawned-child test helpers (`src/cli/boxes/write.rs`, `src/cli/boxes/migrate.rs`, `tests/oss_boundary_contracts.rs`, `tests/cross_process_write_lock.rs`, `tests/cli_write_lock.rs`, `tests/server_exit_record.rs`) that leaked ambient `ANTIGRAVITY_*` / `CODEX_THREAD_ID` env vars during the first cold gate run.
