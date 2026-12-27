---
kind: entry
status: open
title: box check of one box says a cited key names 2 documents when one of them is tracked and gone from disk; the root view counts one
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:fa612236-1abb-479c-8c03-015abbe31113'
severity: low
status_since: 2026-12-27
---

**What happens:** a judged entry rests on a key that two tracked files spell, and one of them was removed with a plain `rm` (not staged). `codescout box <key>` and `check` judge the entry as suspect: "rests on [[k]], which names 2 documents". The listing of the root view does not, because it judged every box from one set.

**Cause (read, not fixed):** `KeyIndex` in `load_for_box_in` (`src/librarian/lifecycle/timeline/load.rs`) leaves out a listed file that is gone from the disk only when the loader tried to read it (`loader.missing`). A key that two files spell is never followed, so the narrow set of one box never finds out that one is gone. The set of all boxes tries every file of every box, and does.

**Seen:** 2026-12-27 on codescout 0.15.0 in a throwaway repository: `runtime_hot.hot` 1 and `collections[runtime].hot` 0 in one `box --json` answer. An unstaged move of an entry between two boxes gives the same state.

**Right answer:** the one of the listing, because the key names one existing file. From branch `perf/box-root-relations` on, the root ledger of the root view comes from the listing, so the root view agrees with itself; `check` and the view of one box are still wrong.

**Possible fix:** test the paths of a `Many` key for existence before it counts as two documents.
