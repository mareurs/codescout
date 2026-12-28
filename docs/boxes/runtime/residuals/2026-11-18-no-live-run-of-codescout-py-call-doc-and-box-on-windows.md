---
kind: entry
status: blocked
title: No live run of codescout py, call doc and box on Windows
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> blocked codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-12-28 edited:revisit_by codescout:996d5de0-d8b4-4216-b8f1-23edf8a252b7'
revisit_by: 2027-01-31
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-21
---

**What is open:** the runner, the door and the box were built and unit-tested for Windows under Wine (`scripts/build-windows.sh test --lib -- cli::py::`, 34 of 34 on 2026-11-18) and cross-linted (`clippy --all-targets -- -D warnings` exits 0). Nobody ran them on a Windows host. CI's windows-gnu steps were not read on a head that carries the fixes.

**What would close it:** one run of `codescout py -` with a script that calls `doc.find`, and one of `codescout call doc`, on a Windows machine; and a read of the CI windows-gnu job on a head at or after `8bdb299cf`.

**Not possible from the Linux host.**

**Blocked 2026-11-21 (operator: 'alege', the session chose):** waits for a Windows host to run the two commands above, and for a push, so that CI's windows-gnu job runs on a head at or after `8bdb299cf` (nothing is pushed unless the operator asks). `revisit_by` 2026-12-21 is 30 days, a date the session picked.

## Now

Checked 2026-12-28: still open, and the operator moved the date to 2027-01-31. CI runs on `master`, `experiments` and pull requests only. Its last run on `experiments`, 2026-12-26, was on `26d78b73d`, a head without `src/cli/py/`, so no Windows or macOS lane has compiled this code yet. A push to `experiments` or a pull request gives the first reading.
