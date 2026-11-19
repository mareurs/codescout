---
kind: entry
status: open
title: No live run of codescout py, call doc and box on Windows
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-18
---

**What is open:** the runner, the door and the box were built and unit-tested for Windows under Wine (`scripts/build-windows.sh test --lib -- cli::py::`, 34 of 34 on 2026-11-18) and cross-linted (`clippy --all-targets -- -D warnings` exits 0). Nobody ran them on a Windows host. CI's windows-gnu steps were not read on a head that carries the fixes.

**What would close it:** one run of `codescout py -` with a script that calls `doc.find`, and one of `codescout call doc`, on a Windows machine; and a read of the CI windows-gnu job on a head at or after `8bdb299cf`.

**Not possible from the Linux host.**
