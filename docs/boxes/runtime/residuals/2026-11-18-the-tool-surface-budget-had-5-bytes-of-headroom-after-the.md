---
kind: entry
status: done
title: The tool surface budget had 5 bytes of headroom after the scripting guide
closed: 2026-11-20
created: 2026-11-18
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/server.rs
status_since: 2026-11-20
---

**What is open:** the re-reviews of 2026-11-18 measured the budget test green with 5 bytes of headroom, at `c204a1f66`, after `scripting` was added to the `get_guide` description. `TOOL_SURFACE_CHAR_BUDGET` is 57_574 (`src/server.rs`) and was not raised. Any later change that adds text to a tool description can fail the test.

**Re-measured 2026-11-18 at `43b818729` (`src/` clean):** the surface is 57444 characters, so the headroom is 130 (`scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`). `doc` is 19601 of it and `librarian` 10178. The headroom is small, not 5; a text of more than 130 characters added to any tool still fails the test. The per-action cost of `doc` is in the horizon experiment `2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per`.

**What would close it:** project 2 frees room (the horizon question `2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which` picks how much), or the budget is raised with a harness reason.
