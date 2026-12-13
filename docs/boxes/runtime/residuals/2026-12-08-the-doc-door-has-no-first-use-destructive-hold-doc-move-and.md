---
kind: entry
status: wontfix
title: 'The doc door has no first-use destructive hold: doc move and forced delete, update, rekey_prefix run without the guide-first stop'
closed: 2026-12-13
created: 2026-12-08
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 edited:direction codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 edited:source codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-13 open -> wontfix codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: four-tools-leave-task-6
status_since: 2026-12-13
---

**What is open:** Before branch four-tools-leave (plan docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, Task 6), a default project had `doc` over MCP, and `Tool::call_content` held the first destructive call of a session (`LibrarianAdapter::is_destructive`: `doc(move)`, forced `delete`/`update`/`rekey_prefix`) until the agent had the guide. Task 6 makes `codescout call doc|librarian` the only route. The door gives a `_guide` after the call (`attach_door_guide`, src/cli/call.rs), not a stop before it. Ruling R17 of that plan's SDD ledger deletes the hold, which no production path reaches any more.

**Where it came from:** Task 6 Opus review, named risk "door guard parity". The door already had this gap in projects with `doc_over_mcp = false` (this repository); Task 6 extends it to every project. The protected-config write guard and the write lock have parity on the door; `security.file_write_enabled` gets parity in Task 6 fix round 1 (ruling R16).

**What would close it:** a decision. Either the door holds the first destructive call per Claude Code session (it has `CLAUDE_CODE_SESSION_ID`) and prints the guide instead of running, or the guide-after-call is accepted as enough and this entry closes `wontfix` with that reason.

## Closed

Ruling 2026-12-13: the guide after the call is enough. The hold would add a second mechanism where the action already protects itself, and it would refuse a call that the agent can undo (IRON LAW 6).

Verified at the bytes, 2026-12-13:
- `delete` and `rekey_prefix` are dry runs unless `force` is set (`codescout call doc help delete`). The dry run is itself a first call, so the `_guide` for `doc.move` and `doc.delete` arrives on it, before any change.
- The dry run names the risk. For a file that is committed with uncommitted edits it prints `file_git_state: committed_with_uncommitted_edits` and `recoverable: ... those edits are lost`, so the one case that git cannot undo is stated before `force=true` is asked.
- `update` has the body-shrink guard (a cut of more than 50% needs `force`). `move` refuses an existing destination and creates no file over another.
- No hold is left in the code (`is_destructive` has no match in `src/`), as ruling R17 of the plan says.

What stays open, and is not this entry: an agent that passes `force=true` on its first call skips the dry run and loses uncommitted edits. It chose `force`, which is the intent the door reads (IRON LAW 6). If a session shows that loss, file it as a bug with the call.
