---
kind: entry
status: done
title: EdgeCache call_edges table is written but never read in production
closed: 2026-12-07
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-04 edited:title codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
status_since: 2026-12-07
---

**What happened or what I chose:** Audited `.codescout/call_edges.db` (`10,146` rows, read-only) against `src/tools/symbol/call_edges/cache.rs` and `src/tools/symbol/call_graph/mod.rs`:
1. `call_edges` (`10,146` rows: `9,773` from `'code-explorer'` in May 2026, `373` from `'codescout'`) is **write-only in production** — `EdgeCache::lookup_callers` and `lookup_callees` (`cache.rs:280-300`) have zero production callers.
2. `CachedResolver::one_hop_at` (`src/tools/symbol/call_graph/mod.rs:489-495`) only reads `call_edge_resolutions` (`0` rows), which `EdgeCache::invalidate_file` (`cache.rs:339-352`) deletes **project-wide** (`DELETE FROM call_edge_resolutions WHERE project_id = ?1`) on every source edit via `Agent::invalidate_call_edges_for` (`src/agent/mod.rs:2478-2505`). Moreover, `CallGraph::call` (`src/tools/symbol/call_graph/mod.rs:792-861`) runs LSP `document_symbols` and walks up to `20,000` files for `language_epoch` before even checking the cache.

**Validation 2026-12-04 (second session, checked against the code and the databases):**
- Confirmed: production writes `call_edges` (`CachedResolver::one_hop_at` calls `EdgeCache::upsert`) and never reads it. Only tests call `lookup_callers` and `lookup_callees` (`src/tools/symbol/call_graph/mod.rs:1070, 2523`). Counts confirmed: `9,773` `code-explorer` rows (2026-05-16 to 2026-05-25), `373` `codescout` rows, `0` resolutions.
- Not a defect: the project-wide resolution wipe is a documented choice (doc comment of `EdgeCache::invalidate_file`, `cache.rs:333-338`). It runs only for a file that can hold a call, and it covers callers in another language family, which the epoch does not see. A narrower invalidation must solve that case first.
- Latency not reproduced: `claude-code` made `25` `call_graph` calls in 30d (last on 2026-11-23). The median is about `1.0 s`, and `3` of the `25` ended at the `60 s` deadline. That tail is language-server waits, not cache misses.

**Resolution 2026-12-07:** Removed the dead `call_edges` table (and its three indexes), `EdgeCache::upsert`, `EdgeCache::lookup_callers`, `EdgeCache::lookup_callees`, `row_to_edge`, and the dead `upsert` call in `CachedResolver::one_hop_at`. `apply_schema` now runs `DROP TABLE IF EXISTS call_edges` so existing `.codescout/call_edges.db` files drop legacy rows on open while keeping `call_edge_resolutions` intact. `EdgeCache::invalidate_file` now returns the deleted `call_edge_resolutions` row count, and `Agent::invalidate_call_edges{,_for}` short-circuits via `can_hold_a_call` before opening SQLite on markdown/TOML/JSON writes. Verified with `cargo test --lib -- call_edges:: call_graph::` (`133 passed; 0 failed`) and `cargo clippy` (default + `--no-default-features`).

**Why it matters later:** Removing the dead `call_edges` table and its `upsert` is cheap cleanup with low priority, because `call_graph` is rarely used. `references` is the larger latency target (see the `references` bug entry of this box).
