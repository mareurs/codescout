---
kind: entry
status: fixed-verified
title: 'search_by_description: include_memories=true always errors on the Qdrant stack although the schema offers it'
closed: 2026-12-15
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
severity: low
status_since: 2026-12-15
tool: search_by_description
---

**Searched:** grep CARGO_ENCODED_RUSTFLAGS over the repo (hit debug logs first, then scripts), search_by_description(include_memories=true) (error: not supported by the Qdrant retrieval stack), memory(read, query), run_command grep on scripts/, read of scripts/slot-pool.sh, box show of the ADR, grep over docs/.
**Found in:** scripts/slot-pool.sh:717-762 and [[2026-11-23-a-lease-sets-cargo-encoded-rustflags-once-from-the-checkout]]; a miner probe run (docs/boxes/quality/probes/files/2026-12-14-how-does-the-context-miner-do-on-hard-questions-superseded/runs.json) also holds a brief with this answer, not used as evidence.
**Worth keeping:** include_memories=true errors on this stack, so memory(action=read, query=...) is the route for semantic memory search; grep of scripts/ is the fastest route to a function.

**Promoted from:** [[2026-12-14-gate-rustflags-search-by-description-with-include-memories]]

## Integration

`semantic_search_surfaces_point_to_memory_query` checks the guidance on the advertised surfaces. `semantic_search_legacy_memory_flag_names_the_working_call` calls the tool with the legacy flag and checks the recovery hint. See [[2026-12-15-search-by-description-advertises-an-always-refused-memory]].

## Closed

Fixed in 6b5511383 (fix cb3e447c3): the schema, the long docs, the manual and the context-miner guide no longer offer include_memories. The parameter still parses and still answers the refusal with memory(action=read, query=...). The context-miner route now names that call. Test: semantic_search_does_not_advertise_include_memories.
