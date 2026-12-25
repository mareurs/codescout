---
kind: entry
status: open
title: The installed binary of 1d89f205e (run_command default 60 s) was built without the full gate and clippy
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:43a23936-25e7-4fd2-b484-f11544bf98da'
status_since: 2026-12-25
---

**State:** merge 1d89f205e (commit 82135779a) on `experiments` changes the default `timeout_secs` of `run_command` from 30 to 60. `./scripts/rb.sh` ran on it on 2026-12-26 and the binary is installed. Nothing is pushed.

**Not run:** `./scripts/gate.sh` and clippy. The operator stopped the gate while it waited for a slot, then asked for the merge and the rebuild. This departs from [[knowledge/adr/2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]], which puts the gate before `rb.sh`.

**Evidence so far:** 13 targeted tests and 1405 of the wide run (`run_command prompts server guide`) passed before the last touch-ups (rustfmt, one comment, one manual line). On the installed binary, a 40 s command with no `timeout_secs` finished, and the schema gives 60.

**Next:** run `./scripts/gate.sh` on `experiments` at the next release, or sooner if the operator asks; close this when it is green.
