---
kind: entry
status: inbox
title: box mv prints a commit line that leaves old-folder deletions unstaged; git add -A on the folder stages them as owner '-' and the foreign-index guard refuses
created: 2026-12-09
entry_kind: friction
friction_kind: other
log:
- '2026-12-09 inbox created codescout:b949dfae-e671-42dd-ba7e-87f6dec218ce'
session: b949dfae-e671-42dd-ba7e-87f6dec218ce
severity: low
status_since: 2026-12-09
tool: codescout box mv
---

No detail given.

## Now

The staging command now names old tracked files as deletions as well as additions and edits. The regression test failed before the fix and passes in both Rust configurations of `scripts/gate.sh --check`. The fix is `4849ed416` (patch-id `0956a8338dadf05a3bff9c1b132f4577e1954f00`). See [[2026-12-09-box-mv-leaves-tracked-source-deletions-outside-the-printed]] for the reproduction and CLI verification. The friction status awaits a re-measurement under the box rules.
