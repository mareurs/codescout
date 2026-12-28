---
kind: entry
status: fixed
title: The manual says a foreign project activates read-only; every activation is read-write
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
- '2026-12-28 open -> fixed codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
severity: med
status_since: 2026-12-28
---

**What is wrong:** `docs/manual/src/tools/activate-project-read-only.md` (in the manual's table of contents) says that `workspace(action: activate)` on another project blocks the write tools until `read_only: false`. It also shows a JSON answer with a `read_only` field.

**What the server does:** every activation is read-write, `read_only` is accepted and changes nothing (`src/tools/config/tests.rs`, `a_leftover_read_only_argument_is_accepted_and_changes_nothing`), and the answer is text.

**Harm:** a reader counts on a write guard that is not there.

**Fix direction:** remove the page, its line in `docs/manual/src/SUMMARY.md` and the text that links it (`docs/manual/src/tools/workflow-and-config.md:273`). `docs/manual/src/concepts/compact-schemas-and-activate-project-safety.md` already says that an activated project is open for writing.

## Closed

Fixed in 474a077ed: the page and its links are gone, and the workspace section states that an activated project is open for writing.
