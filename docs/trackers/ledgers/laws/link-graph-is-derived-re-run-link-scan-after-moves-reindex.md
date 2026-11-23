---
kind: entry
status: in-force
title: Link Graph Is Derived — Re-Run link_scan After Moves/Reindex
anchors:
- src/librarian/tools/context.rs sha256:8bb26c4134f0564033e647d94a38fa16ac1d18a34a72bc47b2ed38ace77310d9
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- `artifact_link` rows do NOT survive durably: the reindex abs_path pre-clean (`catalog/artifact.rs` upsert) CASCADE-drops a moved artifact's links when its id churns.
- Never hand-curate `cites` edges. Cite in prose and run `librarian(action="link_scan", write=true)`. It is an idempotent fixpoint; the scanner owns rel="cites" only and never touches manual rels or supersedes.
- `context(anchor_id=…)` large-hub neighbor starvation is FIXED (2026-07-05, `src/librarian/tools/context.rs::call`): the packing reserves half of `char_cap` for neighbors (`anchor_reserve_cap` in `call`, `anchor_reserve` in `pack_entry_anchor`) and truncates an oversized anchor. Regression test: `anchor_neighbors_are_not_starved_by_oversized_anchor`.
- `codescout call doc '{"action":"graph",…}'` plus targeted `get(heading=…)` remains an alternative, no longer required.
