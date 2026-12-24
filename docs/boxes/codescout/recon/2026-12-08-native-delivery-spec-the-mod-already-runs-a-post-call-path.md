---
kind: entry
status: done
title: 'native-delivery-spec: the mod already runs a post-call path, and the door already writes usage rows'
closed: 2026-12-24
created: 2026-12-08
entry_kind: win
log:
- '2026-12-08 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Before writing the spec for design B (native Read/Edit/Write deliver anchored box entries through a hook), a scout of the seams found three existing parts: (1) the companion mod already runs a generic post-call path after the native call (`afterTool` -> `postTool`, `codescout-companion/hooks/register.ts:450-465`, registered at :911-929 for a tool regex that holds `Bash` but not `Read`, `Edit`, `Write`); (2) the guide ledger is already a file per session (`GuideLedger::load(session_id, dir)`, `src/tools/guide_ledger.rs:207`), and the box CLI already writes a sibling ledger `box-<id>` (`src/cli/boxes/core.rs:281`); (3) a CLI call that bypasses the MCP server already writes its own `tool_calls` row (`src/usage/door.rs`, tool name `call:<tool>`). `anchored_at` (`src/librarian/lifecycle/anchored.rs:64`) has one production caller (`src/tools/core/types.rs:1902`), so no CLI verb delivers anchored entries today; the engine pushes each kind as its own trailing block (`src/engines/emitters.rs:224-266`).

**What I did:** The spec plugs into the existing post-call path, reuses the ledger file and the door's row writer, and adds one verb over `anchored_at` + `emit_anchored_entries`.

**Worth keeping:** Without the scout the spec would have proposed a new PostToolUse hook, a new ledger store and a new usage table: three parallel mechanisms beside ones that exist, against IRON LAW rule 1.

## Closed

The work it describes has ended. The verb landed. (src/cli/boxes/core.rs:423 verb at)
