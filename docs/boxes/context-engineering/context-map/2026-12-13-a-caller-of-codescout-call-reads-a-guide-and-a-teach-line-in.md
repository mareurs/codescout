---
kind: entry
status: current
title: A caller of codescout call reads a guide and a teach line in the _guide string of the answer
anchors:
- src/cli/call.rs#attach_door_guide sha256:709c8a83df4d9efb0c2e5e94aa36f7da2c059e2bb0c71db3eed863c79d184cd6
- src/cli/call.rs#attach_door_teach sha256:b2d95adf5ecb452b7023c487418c414a6c251cb029fadbc0f1606c16aa10de6b
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model or script that runs codescout call
ships: all
status_since: 2026-12-13
---

**When:** `doc` and `librarian` are not MCP tools: a session reaches them through `codescout call` (`src/server.rs`). `run_recorded_tail` (`src/cli/call.rs`) adds the guide (`attach_door_guide`) and the teach line (`attach_door_teach`) to the JSON answer as one `_guide` string. This is the only way a `doc` guide arrives: no `_guide_hint` and no trailing block.
**Fed by:** only a Claude Code session: with no `CLAUDE_CODE_SESSION_ID` nothing is added, so a script or a CI job keeps its answer byte for byte. The first call of each shape in a session gets its section, from its own ledger `door-<session>` under `guide_hints_dir()`. It reuses `emit_guide_sections` with the selector `doc.<action>` and `librarian_content_topic`. `attach_door_teach` adds the anchor line when a `doc create` answer names a spec or plan with no anchors.
**Holds / Must not hold:** holds the guide section of the call shape and the anchor line. Never ships `progressive-disclosure`: the door sets `overflowing: false`. Adds `_guide` only to an object answer, not to an error answer, which carries its own `hint`. Must not stamp the server's ledger: the door keeps one of its own, because the ledger has one writer per file.
