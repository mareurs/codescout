---
kind: entry
status: done
title: A directory search of symbols does not say that a part of the directory could not be read
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:706a30f4-a40c-400a-a71f-f1c440e28959'
- '2026-12-30 open -> done codescout:706a30f4-a40c-400a-a71f-f1c440e28959'
source: grep-and-symbols-async-walks
status_since: 2026-12-30
---

`symbols(name, path=<directory>)` drops the count of walk entries that could not be read. When the name lives only below an unreadable directory, the answer is a zero with no `completeness_warning`, and the pointer search then runs on the premise that nothing went unread. The project search warns in the same case.

The gap is older than 82ffe016f: the walk used `.flatten()`. Since that commit `walk_source_files` counts the errors, and `search_files_restricted` does not read the count. Found in the review of that commit, read in the code, not reproduced.

**Next step:** carry `SourceWalk::errors` in `RestrictedSearch` and add it to the zero warning, with the cause `WalkIncomplete`. Decide first what a directory with no source file should say: `WalkAudit::completeness_warning` also warns on zero accepted files.

## Closed

Fixed in b34a28d41 and 6485d13ed. The zero warns only when an entry could not be read, so a directory with no source file answers as before, and no decision was needed. A glob path is still silent: [[2026-12-30-the-glob-walk-and-the-directory-overview-of-symbols-still]].
