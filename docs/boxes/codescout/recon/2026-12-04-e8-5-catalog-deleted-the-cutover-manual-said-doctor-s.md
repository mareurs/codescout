---
kind: entry
status: done
title: 'e8-5-catalog-deleted: the cutover manual said doctor''s catalog-row checks read the old catalog after E8-4 removed them'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-5 T5 brief said `docs/manual/src/concepts/artifact-cutover.md` needed only a check that its old-schema remedy still holds. Its call table (`librarian(doctor)` row) and its Doctor section still said "the checks of catalog rows (path forms, worktree rows, frontmatter ids, augmentations) read the old catalog". In the code at e8-5 `29268237a`, `src/librarian/tools/doctor.rs` opens the old catalog only in `run_fix` for `fix=export_augmentations` (`connect_old_for_reading`, around :1232); no scan reads it.

**What I did:** Rewrote the two passages to the current situation (E8-5 T5, commit `56a4767e9` on `e8-5-catalog-deleted`).

**Worth keeping:** a slice that removes a reader of the old catalog leaves manual prose naming that reader; grep the manual for "old catalog" per reader removed, not only for the deleted path.

## Closed

The work it describes has ended. Manual page is gone. (docs/manual/src/concepts/artifact-cutover.md no longer exists)
