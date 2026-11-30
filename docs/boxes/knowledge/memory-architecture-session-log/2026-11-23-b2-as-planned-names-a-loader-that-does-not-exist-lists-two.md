---
kind: entry
status: done
title: B2 as planned names a loader that does not exist, lists two tests short and misses a third Declared constructor
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
archived: 2026-11-30
---

## F-8 — B2 as planned names a loader that does not exist, lists two tests short and misses a third Declared constructor

**Valid:** dated 2026-11-23

**Observed:** Scout and build of B2 on `experiments` at b6a756136. Four differences from the plan:

1. The plan says to load the schema of the entry's collection "with the loader `places_as_entry` already uses". `places_as_entry` (`src/librarian/tools/mod.rs`) only places a path with `layout::place`; it loads no schema. The B2 code reads the readme with `load_collection_dir_lenient(root, &place(rel).collection_dir)` in `ensure_box_anchors` (`src/librarian/tools/lifecycle_anchors.rs`). Both arms of `write_anchors` call it. The old arm now keeps the root that `root_and_rel_path` gives; the derived arm asks `root_and_rel_path` for it.
2. The plan lists the refusal text in `src/cli/boxes/write.rs` only. The text is also asserted in `tests/cli_box.rs` (`core_add_with_an_anchor_is_refused_for_a_kind_other_than_decision`) and, as a substring, in a `decisions.rs` test.
3. The plan prints the kinds as `(decision)`. The code prints them as `` (`decision`) ``, so the old assertions on `` `decision` `` hold.
4. `file_decision` reads `Declared` from `box_declarations`. A second constructor of `Declared` sits in `resolve_olds` (`src/memory/intent/decisions.rs`, supersede). It failed to compile until it carried the new field `anchored_kinds`.

A fifth, unplanned fact: `CollectionSchema::anchored()` now holds the default (`decision`) in one place, and `holds_anchors` reads it.

**Resolution:** All four are in the B2 commit. A box whose readme does not load keeps the old rule (`decision` only), so a damaged readme refuses nothing it did not refuse before.

**Index row:** | F-8 | 2026-11-23 | low | plan-drift | fixed-verified | **B2 as planned names a loader that does not exist, lists two tests short and misses a third Declared constructor** |
