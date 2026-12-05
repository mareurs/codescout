---
kind: entry
status: open
title: 'codescout-overseer-boundary: read the consumer''s code path end to end before proposing a cross-repo boundary change'
created: 2026-12-05
entry_kind: lesson
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-05
---

**Rule:** Before proposing a change at a boundary between two repositories, read the consumer side end to end: its schema, the writers that feed it, its test names and the SDK types it depends on. Write the proposal only after that read.

**Applies when:** a decision or plan changes what one repository reads from another (a CLI's JSON, a tool list, a box), or how the consumer gates or stores it.

**Because:** [[2026-12-05-codescout-overseer-boundary-an-unknown-codescout-tool-asks]] (a test recorded an operator ruling the plan contradicted), [[2026-12-05-codescout-overseer-boundary-the-decision-ledger-index]] (the proposed index existed; the real gap was the writer), [[2026-12-05-codescout-overseer-boundary-the-run-time-tool-check-belongs]] (the SDK status can be pending; the chokepoint already existed).
