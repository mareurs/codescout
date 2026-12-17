---
kind: entry
status: fixed
title: Search by description advertises an always-refused memory flag
anchors:
- src/tools/semantic/semantic_search.rs sha256:fcfdfaa229a7d491ce785786d2f8254f4e0ee08640b7fcd99d08bdf2b8d994b7
closed: 2026-12-17
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

The `search_by_description` schema, tool help, and context-miner guide offered `include_memories=true` even though the request parser refuses that value before opening the retrieval client. The live MCP call returned the Qdrant refusal. The live `memory(action="read", query=...)` call returned semantic memory results.

## Reproduction and verification

On `847a1da95`, `semantic_search_surfaces_point_to_memory_query` failed because the tool schema still offered the flag. The fixed schema omits it, and both help surfaces name the memory query. A separate test checks that a legacy request still gets a recoverable refusal with that exact route. All 61 targeted tests passed. Integration verification is pending.

Source friction: [[2026-12-14-search-by-description-include-memories-true-always-errors-on]].

## Fix provenance

- **SHA:** `cb3e447c315e6a64c0f4a16ecccfdac98361fe02` (`integrate/triage-fixes`)
- **patch-id:** `42341b05d74e2e8f18205bb98186280c369d873f`
- **SHA:** `b665e1570f0c8621102f2db0063cf3cf2917195d` (`integrate/triage-fixes`)
- **patch-id:** `955097dc148048d97687f930ac3d1201deb023c0`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: cb3e447c3 is in HEAD; b665e1570 has an equivalent patch in HEAD (git cherry). The test semantic_search_does_not_advertise_include_memories was renamed by 0687c9efb; semantic_search_surfaces_point_to_memory_query and semantic_search_legacy_memory_flag_names_the_working_call pass in a full nextest --lib run (13210 passed).
