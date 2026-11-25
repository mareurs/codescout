---
kind: entry
status: done
title: 'Two stray rows in the real librarian catalog come from an unisolated probe in Task 2 of the default-box build: delete them?'
closed: 2026-11-22
created: 2026-11-22
entry_kind: question
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-11-22 open -> done codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
topics:
- default-box
---

An implementer's probe wrote two rows into the real librarian catalog on 2026-11-22. Their ids are below, and their paths were under a deleted `/dev/shm/kl-K9qI`:

```
63bd39fd2ea4fd6f
51b5e95f985cd90a
```

They were not deleted, because deleting catalog rows needs the operator's word. All later dispatches ran with isolated `LIBRARIAN_DB`, `XDG_STATE_HOME` and `HOME`.

**Needs:** the operator's word, and then a catalog delete by id. Verify first that both ids still exist and that their paths are gone.

## Closed

Deleted on 2026-11-22 with `codescout doctor --fix prune_missing --root /dev/shm/kl-K9qI`, after the operator gave the word. The call removed exactly two artifact rows and no commit rows, and both ids now answer "unknown artifact id". The call deleted at once and not as a preview: see the bug `2026-11-22-codescout-doctor-fix-prune-missing-root-dir-deletes-at-once`.
