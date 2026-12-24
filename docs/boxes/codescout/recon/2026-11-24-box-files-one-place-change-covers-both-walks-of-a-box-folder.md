---
kind: entry
status: done
title: 'box-files: one place() change covers both walks of a box folder, and end needs no code'
closed: 2026-12-24
created: 2026-11-24
entry_kind: win
log:
- '2026-11-24 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** two walks reach a box folder: `list_files` (`src/librarian/lifecycle/collection.rs:198`) gives every file on disk to `place()`, and `scan::list_paths` (`src/librarian/lifecycle/scan.rs:129`) lists only `*.md` through git. `LifecycleTree::build` skips a path for which `place()` returns `None` (`src/librarian/lifecycle/tree.rs:191`), and `end`'s `readiness` (`src/cli/boxes/end.rs:129`) refuses only tree problems, unread files and unparsed entries.

**What I did:** the plan `docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md` puts the skip in `place()` (Task 1) and gives `end` a test instead of a change (Task 9).

**Without the scout:** the plan would have patched `list_files` and the tree walk apart, and changed `end` to carry the folders, which it already does through `move_dir`; and seven other `ls-files` listings (census, derived reader) would have kept keying a committed `files/<k>/readme.md`, which the pre-commit key gate would refuse.

## Closed

The work it describes has ended. box-files design landed. (src/librarian/derived/scan.rs:226 and test at :742 (files/ is no document))
