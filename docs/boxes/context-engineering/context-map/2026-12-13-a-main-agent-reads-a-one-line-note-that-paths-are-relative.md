---
kind: entry
status: current
title: A main agent reads a one-line note that paths are relative to the project root, on the first tool response after an activation or a compaction
anchors:
- src/server.rs#CodeScoutServer/post_process sha256:fd9e803d50b2219f56efc6d46ff2d207f702ea269574cd01f1a09487689cf817
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: the main agent of a session, once per activation or compaction
ships: all
status_since: 2026-12-13
---

**When:** `post_process` appends `[codescout] paths are relative to <root>` to the first eligible response since the server started, since the last `workspace(activate)` of the main agent, or since a compaction (`src/server.rs`). The flag `path_note_emitted_since_activation` holds the once-only gate; `call_tool_inner` clears it for an activation that is not a subagent's and for `post_compact` (`src/server.rs`). A `run_command` response never carries it: `post_process` returns before the note.
**Fed by:** `project_root_for(workspace_override)` shown through `display_path`. The note exists because a tool response strips the project root from paths (`docs/superpowers/specs/2026-08-09-field-aware-path-strip-design.md`).
**Holds / Must not hold:** holds one line and the root, nothing else. Must not reach a subagent through its own activate (`workspace-state.md` says so, and `a_subagent_activate_does_not_rearm_the_status_block`, `src/server/principal_root_tests.rs`, holds it). Must not be added to raw shell output.
