---
kind: entry
status: open
title: 'The doc door has no first-use destructive hold: doc move and forced delete, update, rekey_prefix run without the guide-first stop'
created: 2026-12-08
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 edited:direction codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 edited:source codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
source: four-tools-leave-task-6
status_since: 2026-12-08
---

**What is open:** Before branch four-tools-leave (plan docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, Task 6), a default project had `doc` over MCP, and `Tool::call_content` held the first destructive call of a session (`LibrarianAdapter::is_destructive`: `doc(move)`, forced `delete`/`update`/`rekey_prefix`) until the agent had the guide. Task 6 makes `codescout call doc|librarian` the only route. The door gives a `_guide` after the call (`attach_door_guide`, src/cli/call.rs), not a stop before it. Ruling R17 of that plan's SDD ledger deletes the hold, which no production path reaches any more.

**Where it came from:** Task 6 Opus review, named risk "door guard parity". The door already had this gap in projects with `doc_over_mcp = false` (this repository); Task 6 extends it to every project. The protected-config write guard and the write lock have parity on the door; `security.file_write_enabled` gets parity in Task 6 fix round 1 (ruling R16).

**What would close it:** a decision. Either the door holds the first destructive call per Claude Code session (it has `CLAUDE_CODE_SESSION_ID`) and prints the guide instead of running, or the guide-after-call is accepted as enough and this entry closes `wontfix` with that reason.
