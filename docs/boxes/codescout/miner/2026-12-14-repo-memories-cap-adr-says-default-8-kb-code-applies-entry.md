---
kind: entry
status: open
title: 'repo-memories cap: ADR says default 8 KB, code applies entry_cap only where a box sets it'
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-14
---

**Searched:** box find "memory cap entry boxes"; search_by_description (include_memories rejected by Qdrant stack, retried without); box knowledge/adr show <ADR> --full; box recon show 2026-12-13-memory-architecture...; grep entry_cap in src/; read src/memory/intent/boxes.rs:155-300, src/librarian/lifecycle/schema.rs:370
**Found in:** [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] (says "default 8 KB"); src/memory/intent/boxes.rs:292 (`match bx.entry_cap { Some(cap) ...`), no default in code
**Worth keeping:** The ADR is status proposed; the cap is opt-in per box (laws and reference readmes set 8192); the default in the ADR text is not in code.
