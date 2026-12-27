---
kind: entry
status: fixed
title: box check of one box says a cited key names 2 documents when one of them is tracked and gone from disk; the root view counts one
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:fa612236-1abb-479c-8c03-015abbe31113'
- '2026-12-27 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
---

**What happens:** a judged entry rests on a key that two tracked files spell, and one of them was removed with a plain `rm` (not staged). `codescout box <key>` and `check` judge the entry as suspect: "rests on [[k]], which names 2 documents". The listing of the root view does not, because it judged every box from one set.

**Cause (read, not fixed):** `KeyIndex` in `load_for_box_in` (`src/librarian/lifecycle/timeline/load.rs`) leaves out a listed file that is gone from the disk only when the loader tried to read it (`loader.missing`). A key that two files spell is never followed, so the narrow set of one box never finds out that one is gone. The set of all boxes tries every file of every box, and does.

**Seen:** 2026-12-27 on codescout 0.15.0 in a throwaway repository: `runtime_hot.hot` 1 and `collections[runtime].hot` 0 in one `box --json` answer. An unstaged move of an entry between two boxes gives the same state.

**Right answer:** the one of the listing, because the key names one existing file. From branch `perf/box-root-relations` on, the root ledger of the root view comes from the listing, so the root view agrees with itself; `check` and the view of one box are still wrong.

**Possible fix:** test the paths of a `Many` key for existence before it counts as two documents.

## Fixed (2026-12-27)

Merged in `5a9cffe4e` (`86f34ffe8`):
- Added `KeyIndex::prune_missing_many` and `Loader::prune_missing_many` in `src/librarian/lifecycle/timeline/load.rs` (testing `is_missing_on_disk` only for keys with `paths.len() > 1`, recording newly discovered missing paths in `loader.missing`, and dropping empty sets so 2-of-2 deleted resolves to `Resolution::None`, 1-of-2 deleted resolves to `Resolution::One`, and 1-of-3 deleted resolves to `Resolution::Many` of 2).
- Called in `load_with`, `load_for_entry_from_conn`, and `resolve_olds` (`src/memory/intent/decisions.rs`).
- Verified in worktree: `78/78` `librarian::lifecycle::timeline::`, `21/21` `memory::intent::decisions::`, `8/8` `cli::boxes::judge::`, `tests/cli_box` (`box_check_open_and_root_agree_when_a_duplicate_cited_file_is_deleted_from_disk`), clippy default and `--no-default-features` clean.
