---
kind: entry
status: done
title: 'native-delivery-spec: I proposed to measure tool use that a same-day plan had already measured'
closed: 2026-12-24
created: 2026-12-08
entry_kind: friction
log:
- '2026-12-08 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I told the user I would pull per-tool call counts as step 1 of shrinking the tool surface. A plan written the same day, `docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md`, already holds that evidence (`scripts/probe_tool_surface.py`, 2026-11-08..12-08, 244,571 calls, plus 35 `usage.db` files) and already removes `approve_write`, `onboarding`, `index`, `doc`/`librarian` from MCP. I found it only because the anchored-documents block of a read of `src/cli/call.rs` named it.

**What I did:** Dropped the counting step; the spec for native delivery cites that plan's rule (rare lifecycle work in the CLI, frequent work in MCP tools) and does not repeat its measurement.

**Worth keeping:** Before proposing a step of a direction the user names, search `docs/superpowers/plans/` and `specs/` for files of the last days on the same subject.

## Closed

A general habit that names nothing of this repository. Search recent plans and specs before proposing a step.
