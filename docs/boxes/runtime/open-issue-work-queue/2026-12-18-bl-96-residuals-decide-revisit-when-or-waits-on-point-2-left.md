---
kind: entry
status: open
title: 'BL-96: residuals: decide revisit_when or waits_on (point 2 left)'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-12-18-residuals-cannot-hold-an-open-question-and-revisit-by-takes]]

**Next:** Decide point 2: `revisit_when` or a free-text `waits_on`; 37 files read `revisit_by`.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: da6181f8b is an ancestor of experiments: src/cli/boxes/scratch.rs:77 `("question", ROOT_LEDGER)` in PROMOTE_TARGETS; `revisit_when` is absent from src.
