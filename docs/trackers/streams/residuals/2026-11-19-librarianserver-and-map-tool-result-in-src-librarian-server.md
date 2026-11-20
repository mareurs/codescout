---
kind: entry
status: done
title: LibrarianServer and map_tool_result in src/librarian/server.rs have no callers
closed: 2026-11-20
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md
status_since: 2026-11-20
---

While scouting step 2, the session found that `LibrarianServer` (`src/librarian/server.rs`, near line 50) has no callers and no binary uses it, and `map_tool_result` is its helper. Its own `list_tools` path is not the one the wire uses (`advertised_mcp_tools` in `src/server.rs` is), so it could drift from the real surface unseen.

**Closed 2026-11-20.** Landed as `f9322d61a` (patch-id `76ee08cebf0cb8625a5a072e7e0030fbef2b85ae` over `d274c6ea4..ca2557bb3`, with the other two commits of item 2). `src/librarian/server.rs` is deleted and `pub mod server;` is removed. `references` showed no callers before the delete.

**What closed it:** confirm with `references` that nothing calls either symbol (the scout read it once; re-read before deleting), then delete both and any tests that only exercise them.

**Instrument limit:** a reference search sees Rust callers in this workspace only, not a downstream crate.
