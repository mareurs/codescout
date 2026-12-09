---
kind: entry
status: open
title: The write path has no size cap and an exact-title duplicate check only, and the delivery path sends the bare name list three times
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-4 — The write path has no size cap and an exact-title duplicate check only, and the delivery path sends the bare name list three times

**Observed (2026-11-23):** the facts that the three write rules and the delivery steps of the memory-architecture proposal (`adr` box) rest on.

**Size:**
- No size cap exists for a memory topic or for a box entry. The only size constant under `src/memory` and `src/tools/memory` is `MAX_HASHED_FILE_BYTES` (`src/memory/hash.rs:17`), which is about anchor hashing. A topic write has a shrink guard only (`shrink_guard_error`, `src/tools/memory/mod.rs:181`).
- Topics: 80 live (`.codescout/memories`, `.history/` excluded), 672,938 B; 41 over 4 KB, 26 over 8 KB, 9 over 16 KB. Largest: `eval-design` 71,533 B, `artifact-identity-state` 52,108 B, `gotchas` 40,957 B.
- Box entries: 340 live (`docs/trackers/{ledgers,streams}`, readmes and `archive/` excluded); median 2,722 B, p90 7,618 B, max 90,812 B; 96 over 4 KB.
- `INLINE_BYTE_BUDGET` is 9,000 B (guide `progressive-disclosure`), so an 8 KB entry fits in one inline read.

**Duplicates:**
- `file_entry` (`src/memory/intent/boxes.rs`, the one `add` of the CLI and MCP routes) refuses only a title that a live entry has after `normalise` (lowercase, punctuation removed, whitespace collapsed): `LiveDuplicate` (`boxes.rs:166`, check at `:212-223`). No check by meaning or by anchor exists.
- `find --meaning` works in one box only; the key-less form refuses it (`src/cli/boxes/mod.rs:649-653`).

**Stores and retrieval:**
- A topic has no frontmatter and no owner or box field. `SemanticMemory` holds `project_id`, `bucket`, `title`, `content`, `anchors`, `created_at`, `updated_at` (`src/retrieval/memory_payload.rs:33-40`); `cross_embed_memory` writes `bucket: "structured"` always (`src/tools/memory/mod.rs:363`). Private topics are never embedded (`mod.rs:1257`, `:1432`).
- `MemoryFilter.anchor_path` exists on both backends (`src/memory/semantic_store.rs:36-45`); no action of the `memory` tool uses it.
- Topic queries use `SemanticMemoryStore`; box queries use `doc(find, semantic=…)` in the librarian catalog (`box_query`, `boxes.rs:869-894`).

**Delivery:**
- At session start the full list of names arrives three times: the SessionStart hook (`codescout MEMORIES:`, built by the JS walk in `hooks/detect.mjs`, see [[knowledge-log-memory-architecture-session-log:F-2]]), the `memories` array of `workspace(activate)`, and the "Project Status (details)" block of the first tool response (`build_status_response_block`, `src/prompts/mod.rs:299`). About 7 KB each, about 14 KB duplicated. Each subagent gets another copy through `hooks/subagent-guidance.mjs`.
- No copy has a description line, so the model chooses from slugs.
- The hot view hook (`hooks/hot-view.mjs`, `MAX_COLLECTIONS = 8`) checks collections in alphabetical order, so `runtime` and `work-streams` fall off in this repository.
- Doc drift: `src/prompts/README.md` and the comments at `src/prompts/mod.rs:42-45` imply that the name list is in the server instructions; `persistent_status_segments` filters it out (`mod.rs:263-269`).

**Layering:** `file_entry` sits in `src/memory/intent/boxes.rs`, one end of the open cycle with `src/cli/boxes/read.rs` (residual `2026-11-22-the-box-domain-module-memory-intent-boxes-depends-on-the-cli`).

**Valid:** dated 2026-11-23

**Index row:** | F-4 | 2026-11-23 | med | architectural | open | **No size cap, exact-title duplicate check only, and the bare name list sent three times** |
