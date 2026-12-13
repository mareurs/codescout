---
kind: entry
status: open
title: A call refers to an earlier result instead of retyping it
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: easel/chart
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `data`: "Leave it out to chart the tool result just before this call, as it is: do not type a result again. … Or the id of an earlier result".

**Pattern:** a handle to a prior result. Retyped data costs output tokens and can be copied wrong.

**codescout:** has. The `run_command` schema: "May reference @cmd_* buffers (e.g. grep FAILED @cmd_abc)."
