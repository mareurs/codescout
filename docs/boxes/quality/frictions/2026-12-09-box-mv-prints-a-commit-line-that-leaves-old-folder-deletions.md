---
kind: entry
status: fixed-verified
title: box mv prints a commit line that leaves old-folder deletions unstaged; git add -A on the folder stages them as owner '-' and the foreign-index guard refuses
closed: 2026-12-18
created: 2026-12-09
entry_kind: friction
friction_kind: other
log:
- '2026-12-09 inbox created codescout:b949dfae-e671-42dd-ba7e-87f6dec218ce'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: b949dfae-e671-42dd-ba7e-87f6dec218ce
severity: low
status_since: 2026-12-18
tool: codescout box mv
---

No detail given.

## Now

The staging command now names old tracked files as deletions as well as additions and edits. The regression test failed before the fix and passes in both Rust configurations of `scripts/gate.sh --check`. The fix is `4849ed416` (patch-id `0956a8338dadf05a3bff9c1b132f4577e1954f00`). See [[2026-12-09-box-mv-leaves-tracked-source-deletions-outside-the-printed]] for the reproduction and CLI verification. The friction status awaits a re-measurement under the box rules.

## Closed

Re-measured 2026-12-18: fix 4849ed416 is an ancestor of experiments and installed bb40a5ffc. Replay in a scratch repo with the installed binary: the printed commit line stages the old-folder deletions.
