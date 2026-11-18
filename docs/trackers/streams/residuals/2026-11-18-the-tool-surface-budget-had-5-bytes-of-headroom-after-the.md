---
kind: entry
status: open
title: The tool surface budget had 5 bytes of headroom after the scripting guide
created: 2026-11-18
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/server.rs
status_since: 2026-11-18
---

**What is open:** the re-reviews of 2026-11-18 measured the budget test green with 5 bytes of headroom, at `c204a1f66`, after `scripting` was added to the `get_guide` description. `TOOL_SURFACE_CHAR_BUDGET` is 57_574 (`src/server.rs`) and was not raised. Any later change that adds text to a tool description can fail the test. Measured by the reviewers, not re-measured since.

**What would close it:** project 2 frees room, or a re-measure shows the headroom at the current head.
