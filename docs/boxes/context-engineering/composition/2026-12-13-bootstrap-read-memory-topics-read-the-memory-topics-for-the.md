---
kind: entry
status: current
title: 'bootstrap-read-memory-topics: read the memory topics for the task'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-13-bootstrap-read-memory-topics-read-the-memory-topics-for-the/bootstrap-read-memory-topics.md sha256:dcdeea04d119271faaff17acb2b8057161b035892cb179957ed04013b8a94685
created: 2026-12-13
entry_kind: fragment
log:
- '2026-12-13 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-23 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

**Holds:** Two bullets: read memories for the task via `codescout box memories list` (then `show <entry> --full`) when present; fall back to `memory(action="list")` then `read` for topic stores (split so withholding `memory` keeps the box line).

**Part of:** [[2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or]]

**Provides:** [[2026-12-13-the-prompt-has-the-agent-load-the-project-s-memories-before]]

## Reaffirmed

2026-12-23: Updated for ADR 2026-12-21 (24c33dd32): prefer `codescout box memories` when present, keep `memory(action="list")` as topic-store fallback in a separate bullet so withholding `memory` preserves the box line, and drop deleted hardcoded topic names.

2026-12-24: Use `codescout box memories list` (then `show <entry> --full`, 93195b018) so entry keys list across 1 or N collections in one call.
