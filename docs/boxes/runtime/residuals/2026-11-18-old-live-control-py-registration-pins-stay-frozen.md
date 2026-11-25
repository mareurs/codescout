---
kind: entry
status: done
title: Old live_control.py registration pins stay frozen
anchors:
- docs/superpowers/specs/2026-11-17-python-script-runner-design.md sha256:8bd1e40a380b234864a75289eca48ce0f295b3f044f9d9221438e5e37680c801
closed: 2026-11-18
created: 2026-11-18
direction: code-mode
entry_kind: decision
log:
- '2026-11-18 done created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-22 done confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-22
---

**Decision (operator, 2026-11-18):** the hash pins in the registration files of finished campaigns stay as they are. Those files are frozen records, and a new campaign freezes its files again when it starts. This replaces the sentence in the spec that called the pins an open operator decision.

**Reversible:** yes. Re-pin the files if a finished campaign must be replayed.
