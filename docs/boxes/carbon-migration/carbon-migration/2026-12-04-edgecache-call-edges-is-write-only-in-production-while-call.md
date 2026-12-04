---
kind: entry
status: open
title: EdgeCache call_edges is write-only in production while call_edge_resolutions wipes on every edit
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:anonymous'
status_since: 2026-12-04
---

**What happened or what I chose:** Audited `.codescout/call_edges.db` (`10,146` rows, read-only) against `src/tools/symbol/call_edges/cache.rs` and `src/tools/symbol/call_graph/mod.rs`:
1. `call_edges` (`10,146` rows: `9,773` from `'code-explorer'` in May 2026, `373` from `'codescout'`) is **write-only in production** — `EdgeCache::lookup_callers` and `lookup_callees` (`cache.rs:280-300`) have zero production callers.
2. `CachedResolver::one_hop_at` (`src/tools/symbol/call_graph/mod.rs:489-495`) only reads `call_edge_resolutions` (`0` rows), which `EdgeCache::invalidate_file` (`cache.rs:339-352`) deletes **project-wide** (`DELETE FROM call_edge_resolutions WHERE project_id = ?1`) on every source edit via `Agent::invalidate_call_edges_for` (`src/agent/mod.rs:2478-2505`). Moreover, `CallGraph::call` (`src/tools/symbol/call_graph/mod.rs:792-861`) runs LSP `document_symbols` and walks up to `20,000` files for `language_epoch` before even checking the cache.

**Why it matters later:** Explains why `call_graph` hits `p50=2.2s` / `p95=55s` (`25` calls on `claude-code`, `0` in the last 7d). Either wire per-file `call_edges` reads with scoped invalidation or drop the dead table and stop wiping the whole project cache on one-file edits.
