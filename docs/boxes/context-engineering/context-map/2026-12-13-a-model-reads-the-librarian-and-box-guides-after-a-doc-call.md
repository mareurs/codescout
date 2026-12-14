---
kind: entry
status: current
title: A model reads the librarian and box guides, after a doc call or when it asks for scribe
anchors:
- src/prompts/guides/librarian.md sha256:92245f96116c5ed3871be6bb1744ae698995b90ded4ee62edbf487becaf07d9d
- src/prompts/guides/tracker-conventions.md sha256:6374fc655d58e3958e10c0f99c66dec51761c903e8d831d7726c4e70293ed527
- src/prompts/guides/scribe.md sha256:edf03d29b3d7ae6278dfc3d6e1e3e005b4924aee2a8bf7f9005014db97ee1b9a
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model that tracks work
ships: all
status_since: 2026-12-13
---

**When:** `librarian` and `tracker-conventions` reach a model only through the door: `doc` and `librarian` are not MCP tools, so `attach_door_guide` (`src/cli/call.rs`) adds the section as the `_guide` string of a `codescout call` answer, in a Claude Code session only, once for each shape ([[2026-12-13-a-caller-of-codescout-call-reads-a-guide-and-a-teach-line-in]]). The topic is `librarian_content_topic(answer)`. `librarian.md` ships only the section its `serves:` line names for the call (`doc.find`, `doc.update`, `librarian.doctor` and others). `LibrarianAdapter::relevant_guide_topic` (`src/tools/librarian_adapter.rs`) names the same topics on an MCP path that exists only in the test registry (`src/server.rs`). `scribe` has no trigger: it is pull-only (`PULL_ONLY_GUIDE_TOPICS`, `src/prompts/mod.rs`), reached by `get_guide("scribe")`, the companion hook and the fork's brief.
**Fed by:** nothing at run time: static files.
**Holds / Must not hold:** `librarian.md` holds the artifact model and the write rules for `doc`; `tracker-conventions.md` holds the box layout and the citation grammar in at most 1,024 B (`tracker_conventions_is_one_small_undeclared_topic`); `scribe.md` holds when to hand a tracker job to a fork, the launch and the contract. Must not make `tracker-conventions.md` larger than one small block, because it ships whole.

## Reaffirmed

2026-12-13: re-hashed: @seg markers added, text unchanged
