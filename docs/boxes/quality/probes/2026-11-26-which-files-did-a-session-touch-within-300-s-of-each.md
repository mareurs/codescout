---
kind: entry
status: live
title: Which files did a session touch within 300 s of each semantic_search, as retrieval ground truth?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- retrieval
---

**Measures:** Mines `(query, expected_files)` ground-truth pairs from a project's `usage.db`: for each `semantic_search`, the files touched by `read_file`/`edit_file`/`symbols`/`edit_code` within 300s in the same session

**Run:** `codescout py <attached extract-kotlin-tcs.py> …` → JSON list

**Know before you run it:** **The name is misleading** — nothing in it is Kotlin-specific; it reads any project's `usage.db`. The 300s same-session window is a *behavioural* ground truth, i.e. a heuristic, not a labelled set
