---
kind: entry
status: in-force
title: Link Graph Is Derived — Edit the Citing File, Not the Edge
anchors:
- src/librarian/tools/context.rs sha256:ed82e4195d8ed4cd78083c66526a1eadaabfd1ae00694b191b202cf2f22303cc
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 in-force confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
revisit_by: 2027-02-21
status_since: 2026-11-27
---

- On a derived-index checkout (this repository) a citation edge is not a row: edges come from the files on every read, so a move or a reindex cannot drop one. Only a checkout without the committed `/.codescout/derived.db*` line keeps `artifact_link` rows, and there the reindex abs_path pre-clean (`catalog/artifact.rs` upsert) CASCADE-drops a moved artifact's links when its id churns.
- Never hand-curate `cites` edges. Cite in prose, as `[[key]]` or `[[key:TOKEN]]`, and fix a broken citation by editing the citing file. `librarian(action="link_scan")` reports the dangling, ambiguous and malformed citations and the `legacy_forms`; `write=true` is refused on a derived-index checkout.
- `context(anchor_id=…)` large-hub neighbor starvation is FIXED (2026-07-05, `src/librarian/tools/context.rs::call`): the packing reserves half of `char_cap` for neighbors (`anchor_reserve_cap` in `call`, `anchor_reserve` in `pack_entry_anchor`) and truncates an oversized anchor. Regression test: `anchor_neighbors_are_not_starved_by_oversized_anchor`.
- `codescout call doc '{"action":"graph",…}'` plus targeted `get(heading=…)` remains an alternative, no longer required.

## Reaffirmed

2026-11-27: 2026-11-28: checked at the bytes. Bullets 1 and 2 described the old catalog and were wrong on this derived-index checkout: link_scan reports scope.source "derived" with "nothing to write", and write=true is refused. Both are rewritten, and the title no longer tells the reader to re-run link_scan. Bullet 3 holds (anchor_reserve_cap and pack_entry_anchor in context.rs, the char_cap / 2 reserve, and the test anchor_neighbors_are_not_starved_by_oversized_anchor). The old-catalog fact is kept for a checkout without the committed line: the upsert pre-clean at catalog/artifact.rs:145 and ON DELETE CASCADE on artifact_link in schema.sql. Still teaching the old model, not changed here: docs/conventions/cross-machine-catalog-resume.md:178 and docs/manual/src/concepts/link-scan.md:10.
