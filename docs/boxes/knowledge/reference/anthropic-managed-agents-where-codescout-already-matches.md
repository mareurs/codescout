---
kind: entry
status: in-force
title: 'Anthropic "Managed Agents": Where codescout already matches (each point read in code or memory)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- **codescout is a hand, and a store, not a brain.** There is no generative client in `src/` or `Cargo.toml` (verified 2026-10-19, in `research/agent-memory-frameworks`; not re-checked today). This is the article's split. Approach C of that memory (host-driven scaffolding) is the same stance: durability and querying in the server, generation in the host.
- **Durable logs exist.** The catalog table `events` holds `EventRow { id, artifact_id, kind, payload, anchor_commit, head_commit, author, created_at }` (`src/librarian/catalog/events.rs:7`). UPDATE 2026-12-04: E8-3 deleted the catalog's audit trail (the trigger installs, the shard export and `librarian(action="audit_log")`; an old machine file keeps its triggers), so no positional log of catalog writes remains; the committed `.codescout/audit/*.jsonl` shards stay in git as read-only history that nothing reads. UPDATE 2026-12-04 (E8-5): the old catalog code is deleted, `events.rs` with it, and no code writes the old `events` table; an event is a `## Events` section of a committed file, which the checkout's derived index reads into its `event` table.
- **A derived view outside the window.** The hot view (`codescout hot-view`) reads durable collection state and prints a bounded slice. The session-start hook, not the server, decides to inject it. This is "the harness shapes the context, the store only answers" in miniature.
- **A stable, thin interface.** The hot-view CLI contract (exit 0 = shown; exit 2 + `NOT SHOWN`; any non-zero = not shown, degrade open) is a small `execute`-like shape that a harness can call without knowing what runs behind it.
- **`@ref` buffers** are the working-tier version of "context as an object": a handle to a stored result that the model queries by path. They are in memory only (verified 2026-10-19: nothing is spilled to disk; not re-checked today).

**Part of:** [[anthropic-managed-agents-brain-hands-session-reference-for]]
