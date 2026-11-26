---
kind: entry
status: in-force
title: Link Graph Is Derived — Re-Run link_scan After Moves/Reindex
anchors:
- src/librarian/tools/context.rs sha256:1a9395edd37ec85499b1e1ed02bde20c6cf07aed76ba101b60d9b7b742a700c4
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
revisit_by: 2027-02-21
status_since: 2026-11-26
---

- `artifact_link` rows do NOT survive durably: the reindex abs_path pre-clean (`catalog/artifact.rs` upsert) CASCADE-drops a moved artifact's links when its id churns.
- Never hand-curate `cites` edges. Cite in prose and run `librarian(action="link_scan", write=true)`. It is an idempotent fixpoint; the scanner owns rel="cites" only and never touches manual rels or supersedes.
- `context(anchor_id=…)` large-hub neighbor starvation is FIXED (2026-07-05, `src/librarian/tools/context.rs::call`): the packing reserves half of `char_cap` for neighbors (`anchor_reserve_cap` in `call`, `anchor_reserve` in `pack_entry_anchor`) and truncates an oversized anchor. Regression test: `anchor_neighbors_are_not_starved_by_oversized_anchor`.
- `codescout call doc '{"action":"graph",…}'` plus targeted `get(heading=…)` remains an alternative, no longer required.
