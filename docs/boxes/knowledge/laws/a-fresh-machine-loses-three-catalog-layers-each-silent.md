---
kind: entry
status: dropped
title: A Fresh Machine Loses Catalog Layers, Each Silent Differently
anchors:
- docs/conventions/cross-machine-catalog-resume.md sha256:160d6ad277729b0851352849b496bfb7670cd5f0ad36ed127bde6a092dcceb9c
closed: 2026-12-05
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 in-force confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-05 in-force -> dropped codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-05
---

`~/.local/share/librarian/catalog.db` is machine-local, git-ignored and machine-global (one DB for every repo on the host). A checkout never indexed here arrives missing its semantic index and every artifact augmentation, while markdown bodies look fine.
- `reindex` preserves augmentation keyed by id, so it reports healthy and repairs nothing.
- `codescout call doc '{"action":"get",…}'` returns `augmentation: null` without comment.

Full ordered process: `docs/conventions/cross-machine-catalog-resume.md` (2026-08-28 pull of 437 commits). Do not re-derive it.
- Partition `doctor` output three ways: machine drift / content debt that travels in git / other repos' rows.
- Never `fix=prune_missing` during a resume.

## Reaffirmed

2026-11-27: 2026-11-28: cut to what holds. Removed because the live tools contradict them on a derived-index checkout: the cites-edge claims (edges come from the files; link_scan write=true is refused), and the paragraphs on append_entry, entry_filter worklists, code-owned augmentation and restore tiers (append_entry and augment refuse entry_collection and params). Verified and kept: the catalog file exists at ~/.local/share/librarian/catalog.db (556 MB), doc get answers augmentation null, and doctor still has missing_file and augmentation_declared_but_absent. Not re-verified: that reindex preserves augmentation keyed by id, the three-way split of doctor output, and the steps of the convention it points to (the convention was cut the same way: steps 5 and 7 and the cites-edge text). The second anchor, render_prompt.md, only supported a removed paragraph.

## Closed

The premise is gone. E8 removed the machine-wide `catalog.db` as a store: a checkout now builds its derived index from its own files (`.codescout/derived.db`), and the augmentation travels in git. A fresh machine no longer arrives missing a semantic index or augmentation that only a catalog held. Dropped 2026-12-05 after E8-5. The convention `docs/conventions/cross-machine-catalog-resume.md` still describes the old catalog and needs the operator's decision.
