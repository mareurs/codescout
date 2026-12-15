---
kind: entry
status: landed
title: Search by description advertises an always-refused memory flag
anchors:
- src/tools/semantic/semantic_search.rs sha256:fcfdfaa229a7d491ce785786d2f8254f4e0ee08640b7fcd99d08bdf2b8d994b7
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
- '2026-12-15 open -> landed codescout:anonymous'
severity: low
status_since: 2026-12-15
---

## Summary

The `search_by_description` schema, tool help, and context-miner guide offered `include_memories=true` even though the request parser refuses that value before opening the retrieval client. The live MCP call returned the Qdrant refusal. The live `memory(action="read", query=...)` call returned semantic memory results.

## Reproduction and verification

On `847a1da95`, `semantic_search_surfaces_point_to_memory_query` failed because the tool schema still offered the flag. The fixed schema omits it, and both help surfaces name the memory query. A separate test checks that a legacy request still gets a recoverable refusal with that exact route. All 61 targeted tests passed. Integration verification is pending.

Source friction: [[2026-12-14-search-by-description-include-memories-true-always-errors-on]].

## Fix provenance

- **SHA:** `8360ee63a8f884b3e78441d6339270bd4bf273b4` (`fix/search-memory-guidance`)
- **patch-id:** `8b404a6397c183cd6553a8100cc24ec130fa696e`
