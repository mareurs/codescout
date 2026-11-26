---
kind: entry
status: in-force
title: A Fresh Machine Loses Three Catalog Layers, Each Silent Differently
anchors:
- docs/conventions/cross-machine-catalog-resume.md sha256:3d9f41eb67e002b8a3a95efb439b8925d0e98835dc858511e4a2be6700127661
- src/librarian/tools/legibility_scan/render_prompt.md sha256:d94ef94d16fe416335787ff3e438567ea4358a5fdbd597b3bb40797dbde8974a
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
revisit_by: 2027-02-21
status_since: 2026-11-26
---

`~/.local/share/librarian/catalog.db` is machine-local, git-ignored and machine-global (one DB for every repo on the host). A checkout never indexed here arrives missing its semantic index, its `cites` edges and every artifact augmentation, while markdown bodies look fine.
- `reindex` preserves augmentation keyed by id, so it reports healthy and repairs nothing.
- `codescout call doc '{"action":"get",…}'` returns `augmentation: null` without comment.
- A missing edge looks like an artifact that cites nothing.

Full ordered process: `docs/conventions/cross-machine-catalog-resume.md` (2026-08-28 pull of 437 commits). Do not re-derive it.
- A second `link_scan` reaching `edges_missing[0]` proves the write landed.
- Partition `doctor` output three ways: machine drift / content debt that travels in git / other repos' rows.
- Never `fix=prune_missing` during a resume.

`append_entry` does NOT need an augmentation. `allocate_entry_id` keys on frontmatter (`entry_prefix`, `entry_high_water_<PREFIX>`, both committed). `entry_collection` in `append_entry`'s signature is a caller argument, not a lookup. Measured: 10 unaugmented ledgers, all functional. Augmentation loss costs a prose ledger only the `[LIVE]` prompt.

Restore only what a documented query proves you need.
- Run each tracker's documented `entry_filter` prescriptions. Those returning `entry_filter set but this artifact is not augmented` are the whole worklist. 2026-08-28: 18 unaugmented trackers, 4 with a failing documented query.
- Do not fill the rest just to clear a check; `expects_augmentation` firing is a precise signal that reconstruction converts into a false all-clear.

Check for a code-owned augmentation first; it restores byte-for-byte.
- Example: `legibility-backlog` comes from `src/librarian/tools/legibility_scan/render_prompt.md` + `render_template.j2`, `entry_collection: "candidates"`.
- The owning action does NOT self-heal: `legibility_scan(write=true)` on an existing unaugmented tracker returns `ok: true` WITH a `tracker_error`. Attach the exact bytes, then re-run the action.

Archived bug files quote original calls verbatim: grep the artifact id across `docs/issues/archive/` to recover `entry_collection` and field names. A `prompt` is always reconstruction; label it so in a PROVENANCE paragraph inside the prompt.
