---
kind: entry
status: fixed-verified
title: migrate-memories names the wrong database in its cleanup instruction
closed: 2026-12-18
created: 2026-12-08
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-08 inbox created codescout:anonymous'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
tool: migrate-memories
---

`codescout migrate-memories` reported success and advised deleting `.codescout/embeddings.db`, while its logged source and `--help` pointed to `.codescout/embeddings/project.db`. Reproduced on 2026-12-08 with two empty legacy SQLite databases in an isolated project, one at the default path and one selected with `--db-path` and a space in its name. Both reports named the same obsolete path. The cleanup instruction should name the selected source database and tell the operator to resolve skipped rows before removing it.

## Now

2026-12-08: The success report now names the source the command selected and asks the operator to verify recall and resolve skipped rows before removing it. Repeated the original probe against the rebuilt CLI: both the default path and the explicit `--db-path` containing a space were correct, and both files still existed after migration. The `legacy_import_cleanup_names_the_database_it_opened` integration test covers both forms. Keep this entry in the inbox pending measurement on live calls.

## Closed

Re-measured 2026-12-18: fix 10ff360fb is an ancestor of experiments and installed bb40a5ffc. Isolated replay with the installed binary: the cleanup line names the database the run used.
