---
kind: entry
status: accepted
title: Semantic anchors are a field on the memory record
anchors:
- src/retrieval/memory_payload.rs sha256:d5ff985c1f6b6c773c93adcfb3e0875c90586637ce35f574941a38969e58ee47
- src/tools/memory/mod.rs#cross_embed_memory sha256:7df44a99d6ac2bffe8d2ffb67bd439f0ecd94ad95756259c0b6b399efd6fe32f
- src/tools/memory/mod.rs#find_semantic_anchors sha256:a001cdbf18e661d795fbc971661bd0f394eddb35f9c3f341e2d8da47969cebca
- src/memory/semantic_store.rs#SemanticMemoryStore sha256:69189199e71ff676c8c1e1973e400dcb9cd39d6b55ffcd82fbeee0e1a90f4127
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-27 accepted confirmed codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
source: migrated from docs/adrs/2026-05-13-semantic-anchors-qdrant-payload.md on 2026-11-23
status_since: 2026-12-27
---

**Decision:** The semantic anchors of a memory (the code files its content is about) are a field of the memory record, `SemanticMemory.anchors`, written with the memory in the same upsert. There is no separate anchor table, and an anchor carries no hash.

**Scope:** The semantic memory record, for every `SemanticMemoryStore` backend (Qdrant and sqlite-vec). Not covered: the path anchors of a memory topic (the sidecar of `src/memory/anchors.rs`, refreshed by `refresh_anchors`), which keep their hashes and their own refresh; the anchors of box entries.

**Context:** Decided 2026-05-13, as step 4e of the port of memory retrieval from sqlite-vec to Qdrant ([[2026-05-13-memory-port-to-qdrant-design:L-01]], the removal of the legacy retrieval). Before it, the cross-embed of a memory was in a sqlite-vec table `vec_memories` and its semantic anchors in a second table `semantic_anchors`, both through the `embed::index` helpers that [[2026-05-13-memory-port-to-qdrant-design:L-01]] removed. The cross-embed had moved to a Qdrant `memories` collection, and the question was where the anchors go. An anchor carried a `hash` so that a caller could detect drift. But the anchors of a topic are made again on every `memory(action="write")` of that topic, which is the only place that makes them, so drift detection belongs to that trigger; and chunk hashes already live in the code index.

**What no longer holds:** The 2026-05-13 text said the store is Qdrant, that anchors are written by a second upsert of the memory, that the anchor query is the whole content, and that the default threshold `semantic_anchor_min_similarity` is 0.3 on the fused (RRF) score. As of 2026-11-23: the store is a trait with a Qdrant and a sqlite-vec implementation; the anchors are found before the one upsert; the query is the longest leading slice of the content that fits the embedder's budget (`anchor_query_prefix`, after the long-memory failure of 2026-11-06); the search reranks and the threshold applies to the rerank score when there is one; and the default threshold is 0.1.

**Alternatives considered:**
- Keep `MemoryAnchor.hash` and read the hash from the code-chunk payload when the anchor is made. Lost: it couples the schema of the memory record to the schema of the code chunks.
- A periodic refresh of anchors in the background. Lost: a scheduler and a new failure mode for a need that no caller had.
- Keep the sqlite `semantic_anchors` table for staleness and move only the search. Lost: it keeps the legacy dependency that [[2026-05-13-memory-port-to-qdrant-design:L-01]] removes, and it adds a third store.

**Consequences:** Now easier: one record, one write, one store trait; a filter on `anchors[].path` lists the memories about a file, on every backend. Now harder: making anchors needs the code search stack (an embedder and a populated code index; with Qdrant, a reachable daemon). When the search fails, the memory is filed without semantic anchors and the write returns a warning, so a project that was never indexed gets memories with no semantic anchors. Between two writes of a memory, nothing says that a semantic anchor went stale.

**Change scenarios absorbed:** A new memory store backend: the sqlite-vec store came after this decision and keeps the anchors in its JSON payload with no change to the record. A change of the code search scoring: only the threshold moves, not the schema.

**Revisit-when:** A caller needs to know that a semantic anchor went stale between two writes of its memory. Then the detection goes into the code index (chunk hashes), not into a field of the memory record.

**Evidence:** As of 2026-11-23:
- `src/retrieval/memory_payload.rs:27-41`: `MemoryAnchor { path }`, with no hash, and `SemanticMemory.anchors: Vec<MemoryAnchor>` with `#[serde(default)]`.
- `src/tools/memory/mod.rs:339-371` (`cross_embed_memory`): the anchors are found first, a failure becomes a warning and an empty list, then one `store.upsert` writes the memory with its anchors.
- `src/tools/memory/mod.rs:470-528` (`find_semantic_anchors`): `search_code` with `exclude_languages: ["markdown"]` and `rerank: true`, one anchor per file, the threshold on `rerank_score` or else the fused score, files that a path anchor already holds left out.
- `src/memory/semantic_store.rs:51` (`SemanticMemoryStore`), implemented for Qdrant (`:119`) and for sqlite-vec (`src/memory/sqlite_semantic_store.rs:102`); both filter `anchor_path` over `anchors[].path`: Qdrant in the query (`semantic_store.rs:154` passes it to `memory_list_filtered`, which adds `Condition::matches("anchors[].path", …)` at `src/retrieval/memory.rs:191`), sqlite-vec in Rust over the decoded payload (`sqlite_semantic_store.rs:251`).
- `src/config/project.rs:676-681`: the default threshold is 0.1.
- No `semantic_anchors` table exists in `src/`; the name is left only in comments.

## Amendments

2026-12-21: `memory(topic=…)` / `SemanticMemoryStore` is deprecated by [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]. This ADR stays `accepted` only while `.codescout/private-memories/`, `.codescout/projects/*/memories/`, and external consumer repos remain on topics.

## Reaffirmed

2026-11-27: Checked at the bytes on 2026-11-28. The decision holds. MemoryAnchor is { path } with no hash, and SemanticMemory.anchors is serde(default). cross_embed_memory finds the anchors first, turns a failure into a warning with an empty list, then does one upsert. find_semantic_anchors still excludes markdown, reranks, keeps one anchor per file, thresholds on rerank_score then the fused score, and leaves out path-anchor files. The default min similarity is 0.1, and top_n is 10. Both backends filter anchor_path over anchors[].path (Qdrant condition in retrieval/memory.rs:191; sqlite-vec in sqlite_semantic_store.rs:248). No semantic_anchors table exists. Changes since 2026-11-23 do not touch the decision: the anchor query is a prefix of the content that fits the embedder budget, and SearchOpts carries two new fields set to their defaults (archived, exclude_paths).

2026-12-20: Checked at the bytes. The decision holds: the anchors are found first and written with the memory in one upsert. Changed in `cross_embed_memory`: the call resolves two keys (`semantic_keys_at`); the anchor search reads the code index under the main checkout's key, where a worktree's files are, and the memory row keeps the worktree's own key as `project_id`. `find_semantic_anchors` sets one new `SearchOpts` field to its default (`path: None`).

2026-12-27: Checked at the bytes. The decision holds: the anchors are found first and written with the memory in one upsert, and a failed search files the memory without anchors and warns. Changed in `find_semantic_anchors`: before the search it asks who holds the index under that name (`CodeChunkSearch::other_index_owner`), compared with the directory of the project the call names (`Agent::checkout_keys_and_dir`, which replaced `semantic_keys_at` here); an index of another repository is an error, so its paths are never stored. The threshold and the count come from `MemorySection`.
