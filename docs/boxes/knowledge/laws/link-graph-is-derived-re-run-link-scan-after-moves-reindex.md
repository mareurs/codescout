---
kind: entry
status: in-force
title: Link Graph Is Derived — Edit the Citing File, Not the Edge
anchors:
- src/librarian/tools/context.rs sha256:78e08afd155c61b1aed0b7d198d17dc5848aec36d3c0761c6ae7eb79b2cb7519
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 in-force confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-28 in-force confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
revisit_by: 2027-02-21
status_since: 2026-11-28
---

- On a derived-index checkout (this repository) a citation edge is not a row: edges come from the files on every read, so a move or a reindex cannot drop one. `context` refuses a checkout that has not committed the `/.codescout/derived.db*` line, at scope `project` and `repo` (`derived_checkout_for_read`).
- Never hand-curate `cites` edges. Cite in prose, as `[[key]]` or `[[key:TOKEN]]`, and fix a broken citation by editing the citing file. `librarian(action="link_scan")` reports the dangling, ambiguous and malformed citations and the `legacy_forms`; `write=true` is refused on a derived-index checkout.
- `context(anchor_id=…)` large-hub neighbor starvation is FIXED (2026-07-05, `src/librarian/tools/context.rs::call`): the packing reserves half of `char_cap` for neighbors (`anchor_reserve_cap` in `call`, `anchor_reserve` in `pack_entry_anchor`) and truncates an oversized anchor. Regression test: `anchor_neighbors_are_not_starved_by_oversized_anchor`.
- `codescout call doc '{"action":"graph",…}'` plus targeted `get(heading=…)` remains an alternative, no longer required.

## Reaffirmed

2026-11-27: 2026-11-28: checked at the bytes. Bullets 1 and 2 described the old catalog and were wrong on this derived-index checkout: link_scan reports scope.source "derived" with "nothing to write", and write=true is refused. Both are rewritten, and the title no longer tells the reader to re-run link_scan. Bullet 3 holds (anchor_reserve_cap and pack_entry_anchor in context.rs, the char_cap / 2 reserve, and the test anchor_neighbors_are_not_starved_by_oversized_anchor). The old-catalog fact is kept for a checkout without the committed line: the upsert pre-clean at catalog/artifact.rs:145 and ON DELETE CASCADE on artifact_link in schema.sql. Still teaching the old model, not changed here: docs/conventions/cross-machine-catalog-resume.md:178 and docs/manual/src/concepts/link-scan.md:10.

2026-11-28: 2026-11-28: checked against f9573724a (E7e-1 Task 1), which added the read gate at the entry of context.rs. Bullet 3 holds: anchor_reserve_cap (char_cap / 2), pack_entry_anchor and the test anchor_neighbors_are_not_starved_by_oversized_anchor are unchanged. Bullet 1 now says what the gate does: context refuses a checkout that has not opted in, at scope project and repo, and the old-catalog sentence is gone because an agent can no longer reach that state through context. The other read verbs were not read here.
