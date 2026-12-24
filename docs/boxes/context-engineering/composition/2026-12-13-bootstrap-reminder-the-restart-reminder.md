---
kind: entry
status: current
title: 'bootstrap-reminder: the restart reminder'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-13-bootstrap-reminder-the-restart-reminder/bootstrap-reminder.md sha256:f8c1b4cbfa05d290b3bd9ba3b4bf81ba6e7833b5c048c6f39cbfb7039e0dd5b6
created: 2026-12-13
entry_kind: fragment
log:
- '2026-12-13 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-23 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

**Holds:** Two short paragraphs after a restart: load project memories via `codescout box memories list` when present and run reconnaissance before a contract change; fall back to `memory(action="list")` then matching topics for topic stores (split into its own paragraph so withholding `memory` preserves the restart reminder).

**Part of:** [[2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or]]

**Provides:** [[2026-12-13-the-prompt-has-the-agent-load-the-project-s-memories-before]] [[2026-12-13-the-prompt-has-the-agent-run-reconnaissance-before-a]]

## Reaffirmed

2026-12-23: Updated for ADR 2026-12-21 (24c33dd32): prefer `codescout box memories` when present, keeping `memory(action="list")` as topic-store fallback.

2026-12-24: Split `memory(action="list")` fallback onto its own paragraph (93195b018) so withholding `memory` keeps the restart reminder and recon rule; use `codescout box memories list`.
