---
kind: entry
status: done
title: 'artifact-identity E8-4: removing the startup catalog open changed a cli_box test the plan did not list'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-4 plan listed the compile sites of `ToolContext.catalog`. `tests/cli_box.rs` `a_plain_find_needs_no_librarian_context…` broke the librarian context with a directory at `LIBRARIAN_DB`. After the startup `Catalog::open_with_workspace` went, that context opened and the test no longer broke it. A rename of the field does not show this: the test names no field.

**What I did:** T5 broke the context with an unparseable `LIBRARIAN_WORKSPACE` file instead. The test's `--meaning` half confirms in the same setup that the context fails.

**Worth keeping:** When a slice removes a side effect of startup (an open, a create, a migration), grep the tests for the env vars and files that provoked a failure of that side effect. A compile scout cannot find them.

## Closed

A general habit that names nothing of this repository. Grep tests for the env vars or files that provoked a removed startup side effect.
