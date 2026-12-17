---
kind: entry
status: dropped
title: 'Deleting a moved box leaves catalog rows: the doctor reports missing_file, and a row that holds an event survives every reindex'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** I moved the 8 entries of the claude-plugins box `box-migration` to codescout and ran `git rm` on the folder. `librarian(action="doctor")` then reported 9 `missing_file` violations for that folder. A sweep would read them as decay of the corpus. `librarian(action="reindex")` removed 8 rows and kept 1 (`vanished_kept_ids`), because the row of the `done` entry held one event. The doctor counts a kept row on every run. A graft cannot fix it here, because the new entry lives in another repository.

**What I did:** I ran the reindex right after the deletion. Then I ran `doc(action="delete", id=<kept id>)` as a dry run (1 event, 0 links, 0 augmentation, file state unknown) and again with `force=true`. The entry's own `log:` line travelled with the file, so no history was lost.

**Worth keeping:** After a `git rm` of migrated files, run `librarian(action="reindex")` and read `vanished_kept_ids`. For each kept row, graft it when the new home is in the same repository, and delete it after a dry run when the new home is in another one.

## Closed

Swept 2026-12-17. The catalog was deleted in E8 (e6b8d3df1); vanished_kept_ids is gone from src.
