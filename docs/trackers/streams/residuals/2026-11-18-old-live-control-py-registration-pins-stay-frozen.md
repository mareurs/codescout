---
kind: entry
status: done
title: Old live_control.py registration pins stay frozen
closed: 2026-11-18
created: 2026-11-18
direction: code-mode
entry_kind: decision
log:
- '2026-11-18 done created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-18
---

**Decision (operator, 2026-11-18):** the hash pins in the registration files of finished campaigns stay as they are. Those files are frozen records, and a new campaign freezes its files again when it starts. This replaces the sentence in the spec that called the pins an open operator decision.

**Reversible:** yes. Re-pin the files if a finished campaign must be replayed.
