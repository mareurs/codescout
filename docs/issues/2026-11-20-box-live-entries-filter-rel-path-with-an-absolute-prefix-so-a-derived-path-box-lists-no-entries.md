---
status: fixed
opened: 2026-11-20
closed: 2026-11-20
severity: medium
owner: marius
related: []
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
kind: bug
unverified: 'CLEARED 2026-11-20. Was: the fix SHA and patch-id were not in this file, because the fix and this file were one commit and a commit cannot name itself; the pair is recorded below.'
---

# BUG: a box on a derived-path checkout lists no entries, because `live_entries` filters `rel_path` with an absolute prefix

## Summary
`memory`'s box verbs (`list`, `add`, `edit`, `now`, `close`, `query`) look up the live entries of a box with a `doc(find)` whose `rel_path` filter carries the box folder as an ABSOLUTE prefix. In a checkout that has opted in to the derived read, `rel_path` is matched as the repository-relative path, so the filter matches no row: every box on such a checkout looked empty. Found while moving the consumers of `find` and `get` results to "`id` when present, else `key`" (plan E4c-2, Task 1, invariant I7).

## Class fit
The value (`/abs/checkout/docs/trackers/ledgers/notes/`) is exact in the absolute-path frame and is published under a field whose name and derived-path meaning state the repository-relative frame; on the old catalog the same field name is an alias for the absolute `abs_path` column, so the same value was right there. Only the binding between the value and the name is wrong, and every instrument aimed at the value (the old-path box tests, which pass) confirms it. It differs from the class's other members in that one field name has two frames by store, so the caller was right under one engine and wrong under the other.

## Symptom (Effect)
On a derived-path checkout, `box_list` returns `count: 0` for a box that has entries, and the verbs that look an entry up by title refuse. `box_add` does not see an existing entry of the same title, so the duplicate check passes and `doc(create)` then refuses with a different text:

```
path exists: docs/trackers/ledgers/notes/2026-11-20-cache-policy.md; give another title, or update the entry that is there
```

`box_edit`, `box_now` and `box_close` answer "box `notes` has no live entry titled `...`".

## Reproduction
Commit `c8d7acac7` on `feat/e4c2-contract-20261120`. The new test `live_entries_find_the_entries_of_a_box_by_a_repository_relative_prefix` (`src/memory/intent/boxes.rs`, module `tests`) makes two boxes on an opted-in checkout (`derived::testkit::opted_in`, a context built `with_derived_reads()`), adds three entries through `doc(create)`, and asks `live_entries` for the entries of `notes`.

```
TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib memory::intent::boxes
```

## Environment
Linux 7.2 zen, rustc 1.99.1, codescout 0.15.0, a checkout whose committed `.gitignore` carries the catalog's ignore line (the derived read's opt-in).

## Root cause
`live_entries` builds the filter value from the box folder as `doc(get)` names it: `let prefix = format!("{}/", bx.dir)` (`src/memory/intent/boxes.rs:232` at `c8d7acac7`), where `bx.dir` is the parent of the readme's `abs_path` (`:151`), and sends it as `"filter": { "rel_path": { "contains": prefix } }` (`:239`). On the old catalog `rel_path` is an alias for the absolute `abs_path` column (`src/librarian/filter.rs:215-231`), so an absolute substring matches. On the derived path `rel_path` is matched as the repository-relative path (`src/librarian/filter.rs:377-378`; the page is built in `src/librarian/tools/find_derived.rs`, `derived_page`), so `/abs/checkout/docs/...` is contained in no `rel_path` and the page is empty. The second half of the same assumption is `is_entry` (`:273`), which compares the item's `abs_path` with the absolute folder.

measured 2026-11-20: the new derived-path test, run before the fix, failed with `left: []` / `right: ["Alpha one", "Beta two"]` from `live_entries`, and the duplicate-title test failed with the `path exists:` text above. After the fix both pass.

## Evidence
`TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib memory::intent::boxes` before the fix: 19 passed, 4 failed (the three derived-path tests that look entries up, and `box_add_on_the_derived_path_names_the_entry_by_key`). The old-path tests (an unconfigured checkout) passed, which is why the suite never saw it: every box test ran on the old catalog.

## Hypotheses tried
1. **Hypothesis:** the derived `find` matches `rel_path` against the absolute path as the old catalog does. **Test:** the derived-path test above with the absolute prefix. **Verdict:** rejected; the page is empty.

## Fix
`open_box` reads the readme's `rel_path` as well as its `abs_path` and keeps the folder in both frames (`BoxInfo.rel_dir`, `BoxInfo.abs_dir`). `live_entries` filters with the repository-relative prefix when `doc(get)` gave one (`BoxInfo::find_prefix`), else the absolute one, and `BoxInfo::holds_entry` compares the item's `rel_path` with the repository-relative folder, else its `abs_path` with the absolute one. Entries are named by `reference_of` (the item's `id`, else its `key`), and their shown path is the item's `abs_path`, else its `rel_path`. On the old catalog every value is the one it was (the old-path tests are unchanged and pass). A semantic `find` is answered from the old catalog (items with `abs_path`, no `rel_path`), so when the readme is named by `rel_path` only, `open_box` takes the absolute folder from the git root and `rel_dir` (`box_query_on_the_derived_path_finds_its_entries`, fix round 1).

## Fix provenance

- **SHA:** `81a73fe2a7beaf92d6ab912b86bc8339c5e08f57` (`feat/e4c2-contract-20261120`)
- **patch-id:** `2a7930297d88bec150684636def80f30d1aa3331`

The fix and this file were one commit, so the pair was recorded in the next commit (the fix round that follows it).

## Tests added
`src/memory/intent/boxes.rs`, module `tests`: `live_entries_find_the_entries_of_a_box_by_a_repository_relative_prefix`, `box_add_on_the_derived_path_refuses_a_live_entry_with_the_same_title`, `box_add_on_the_derived_path_names_the_entry_by_key`, `box_edit_reaches_an_entry_when_the_find_item_has_no_id`. Mutation, shown red and reverted: `open_box` reads `abs_path` only (all four fail).

## Workarounds
Use the box's own scripts (`codescout box <key> add` and the rest read `find` through the CLI helper, which already filters with the repository-relative prefix), or `doc(find)` with a repository-relative `rel_path` filter.

## Resume
N/A (fixed).

## References
- `src/memory/intent/boxes.rs` (`open_box`, `BoxInfo`, `live_entries`), `src/librarian/filter.rs:215-231`, `:377-378`, `src/librarian/tools/find_derived.rs`.
- Plan `docs/superpowers/plans/2026-11-20-artifact-identity-plan-e4c2-contract.md`, Task 1 (invariant I7).
