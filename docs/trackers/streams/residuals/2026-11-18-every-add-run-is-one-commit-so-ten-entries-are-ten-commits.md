---
kind: entry
status: open
title: Every add run is one commit, so ten entries are ten commits
created: 2026-11-18
direction: box
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: .codescout/scripts/residuals/add.py
status_since: 2026-11-18
---

**Observed 2026-11-18:** filing the first residuals through `codescout box residuals add` made one commit per run, each holding only its entry (the `commit: new-entries` rule works as written): ten entries, ten commits plus one for the measurement. The history is exact and the cost is noise in `git log`.

**Idea, not decided:** let `add` take a JSON array and file it in one run, so one batch is one commit. The box already names the commit by the run's trailer `Codescout-Box-Run`, so one run with many entries fits the model. A duplicate-title refusal would then apply per entry and must say which one.
