---
kind: entry
status: done
title: The installed binary of 1d89f205e (run_command default 60 s) was built without the full gate and clippy
closed: 2026-12-26
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:43a23936-25e7-4fd2-b484-f11544bf98da'
- '2026-12-26 open -> done codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
status_since: 2026-12-26
---

**State:** merge 1d89f205e (commit 82135779a) on `experiments` changes the default `timeout_secs` of `run_command` from 30 to 60. `./scripts/rb.sh` ran on it on 2026-12-26 and the binary is installed. Nothing is pushed.

**Not run:** `./scripts/gate.sh` and clippy. The operator stopped the gate while it waited for a slot, then asked for the merge and the rebuild. This departs from [[knowledge/adr/2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]], which puts the gate before `rb.sh`.

**Evidence so far:** 13 targeted tests and 1405 of the wide run (`run_command prompts server guide`) passed before the last touch-ups (rustfmt, one comment, one manual line). On the installed binary, a 40 s command with no `timeout_secs` finished, and the schema gives 60.

**Gate of 2026-12-26 (started 01:07 on 72c08e146, before the merge 09f7b5b26):** red, exit 1. fmt, both clippy runs and the light Python lane (3461 tests) passed; 15253 of 15258 Rust tests passed. The five red ones are `lsp::client::tests` that start rust-analyzer (three `follows_a_write_made_outside_codescout`, `prepare_call_hierarchy_follows_…` and `workspace_symbols_returns_project_symbols`). The four write tests failed at their baseline poll, before the step they test. All five passed in one targeted rerun at 02:48 (8 of 8 with their siblings; `src/lsp` unchanged between the two trees). See [[runtime/open-issue-work-queue/2026-12-18-bl-86-oversubscribed-core-test-failures-close-the-fixed]].

**A later install, 2026-12-26 02:48:** the binary was built again and now holds the box speed fix (09f7b5b26, 6 Rust files), which the gate above did not cover.

**Next:** run `./scripts/gate.sh` on `experiments` at the next release, or sooner if the operator asks; close this when it is green.

## Closed

`./scripts/gate.sh --check` on `experiments` at 24171c559, 2026-12-26 08:13 to 08:51: exit 0. Rust 15274 of 15274 passed (73 skipped), doctests passed, light Python lane 3461 passed, fmt and both clippy runs passed. The commit holds bf4a102c7, 1d89f205e and 09f7b5b26, and it is the Rust code of the binary installed at 08:13 by `./scripts/rb.sh`. The gate ran after that build, not before it. A merge of slot-pool scripts (28a19a782) landed on the checkout at 08:48, near the end of the run. Not covered: lean tests, the heavy Python suites, `server-stack`, the ONNX path.
