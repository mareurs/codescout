---
kind: entry
status: inbox
title: 'search_by_description: include_memories=true always errors on the Qdrant stack although the schema offers it'
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
severity: low
status_since: 2026-12-14
tool: search_by_description
---

**Searched:** grep CARGO_ENCODED_RUSTFLAGS over the repo (hit debug logs first, then scripts), search_by_description(include_memories=true) (error: not supported by the Qdrant retrieval stack), memory(read, query), run_command grep on scripts/, read of scripts/slot-pool.sh, box show of the ADR, grep over docs/.
**Found in:** scripts/slot-pool.sh:717-762 and [[2026-11-23-a-lease-sets-cargo-encoded-rustflags-once-from-the-checkout]]; a miner probe run (docs/boxes/quality/probes/files/2026-12-14-how-does-the-context-miner-do-on-hard-questions-superseded/runs.json) also holds a brief with this answer, not used as evidence.
**Worth keeping:** include_memories=true errors on this stack, so memory(action=read, query=...) is the route for semantic memory search; grep of scripts/ is the fastest route to a function.

**Promoted from:** [[2026-12-14-gate-rustflags-search-by-description-with-include-memories]]
