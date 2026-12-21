---
kind: entry
status: in-force
title: '`.codescout/embeddings/*.db` May Belong To A Backend That Is Not In Use'
anchors:
- src/retrieval/code_store.rs sha256:ff1a2b22fe007ecd49e9e832709681db07270b9a8f594fe692c167ef58a3f326
- docs/PROBES.md sha256:7c9f7adeb7fc4b7a2c3a67fc34c365555869d1629c710b4788da79b3b3ddbf24
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-26 in-force confirmed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-28 in-force confirmed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-21
status_since: 2026-12-21
---

Read the resolved backend before quoting any number about "the index."
- `VectorBackend::resolve` (`src/retrieval/code_store.rs`) reads `CODESCOUT_VECTOR_BACKEND`. When unset and the binary is built with `server-stack`, it defaults to Qdrant.
- The sqlite-vec files (`.codescout/embeddings/<project>.db`) are then leftovers from an earlier lite-stack run, and they keep answering queries consistently.
- Measured 2026-08-26: live tool (Qdrant) 1611 distinct files, 47 647 chunks, 6 paths absent from disk; `codescout.db` 1593 files, 46 979 chunks, 18 paths absent.
- Rule: use `codescout index --status` or `codescout index --verify`, not `sqlite3`.
- Nothing catches this on its own. A bounded `sqlite3` read is not IL-3-blocked. Every query returns consistent numbers (no zero, no error for [[a-truncated-read-is-a-floor-never-a-count-and-a-zero-is]] and [[a-predicate-supplied-from-memory-fails-silently-run-a]]). A passing positive control shows the predicate discriminates, not which database it ran in.
- `chunks_without_vectors` from `codescout index --verify` is a real measurement only under sqlite-vec. Qdrant returns 0 structurally.
- See `bug-fix-session-log:F-66`, `reconnaissance-patterns:R-116`, `tool-usage-patterns:T-28`.

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Verified VectorBackend::resolve in src/retrieval/code_store.rs (still defaults to Qdrant under server-stack) and docs/PROBES.md. Updated index(action=...) rule to codescout index --status / --verify after 5068118c6 removed the MCP index tool.
