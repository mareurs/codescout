---
kind: entry
status: done
title: Old live_control.py registration pins stay frozen
anchors:
- docs/superpowers/specs/2026-11-17-python-script-runner-design.md sha256:4c3b834c0d1f1a02496c29d3b9860264d1765f536792e06350337a472afd7f5d
closed: 2026-11-18
created: 2026-11-18
direction: code-mode
entry_kind: decision
log:
- '2026-11-18 done created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-22 done confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-12-13 done confirmed codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-12-13
---

**Decision (operator, 2026-11-18):** the hash pins in the registration files of finished campaigns stay as they are. Those files are frozen records, and a new campaign freezes its files again when it starts. This replaces the sentence in the spec that called the pins an open operator decision.

**Reversible:** yes. Re-pin the files if a finished campaign must be replayed.

## Reaffirmed

2026-12-13: 2026-12-13: checked at the bytes. The decision stands, and nothing on this branch is left for it to govern. The anchor changed only because the python-script-runner spec gained an `anchors:` block (ddf908585); the spec still states the decision (line 304). `tools/setup-ab-eval/live_control.py` and the registration files are gone from this branch: commit 89b895005 (2026-11-25) extracted the Setup A/B harness and says it keeps them on `research/setup-ab-eval`. That branch is not in this clone (`git branch -a --list '*setup-ab-eval*'` lists none), so I did not check the files there. The rule "a finished campaign's pins stay frozen" applies wherever the files live now.
