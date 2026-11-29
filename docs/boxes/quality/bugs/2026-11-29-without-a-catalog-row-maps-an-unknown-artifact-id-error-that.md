---
kind: entry
status: open
title: without_a_catalog_row maps an unknown-artifact-id error that no production doc get gives any more
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-29
anchors:
- src/memory/intent/boxes.rs sha256:f37ac64b9ed1bbbb0957ad40c8d709a340ab62bc021828e8070fd28d5e653e89
---

## Symptom

`without_a_catalog_row` (`src/memory/intent/boxes.rs:~1854`) turns the error text "unknown artifact id" into a note. Since E7e-5 no production `doc(get)` gives that text. The function is dead in production, and tests pin it through fake doors.

## Evidence

Found by E7e-5 Task 6 and its review. Callers: `boxes.rs:~1273`, `boxes.rs:~1794`, `src/memory/intent/decisions.rs:~228`. Only the fake doors `src/cli/boxes/write.rs:~2346` and `src/cli/boxes/promote.rs:~1326` emit the text. The base commit of the task already treated it as unreachable.

## Fix

Delete the function, its three callers' branches and the fake-door tests in one follow-up.
