---
kind: entry
status: fixed
title: without_a_catalog_row maps an unknown-artifact-id error that no production doc get gives any more
anchors:
- src/memory/intent/boxes.rs sha256:f37ac64b9ed1bbbb0957ad40c8d709a340ab62bc021828e8070fd28d5e653e89
closed: 2026-12-03
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-03 open -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-03
---

## Symptom

`without_a_catalog_row` (`src/memory/intent/boxes.rs:~1854`) turns the error text "unknown artifact id" into a note. Since E7e-5 no production `doc(get)` gives that text. The function is dead in production, and tests pin it through fake doors.

## Evidence

Found by E7e-5 Task 6 and its review. Callers: `boxes.rs:~1273`, `boxes.rs:~1794`, `src/memory/intent/decisions.rs:~228`. Only the fake doors `src/cli/boxes/write.rs:~2346` and `src/cli/boxes/promote.rs:~1326` emit the text. The base commit of the task already treated it as unreachable.

## Fix

Delete the function, its three callers' branches and the fake-door tests in one follow-up.

## Closed

Fixed by 9ebc88830 (E8-2 T1): `without_a_catalog_row` and the inline `set_anchors` copy in decisions.rs are deleted. Box verbs hand `doc` the entry's key (`entry_handle` returns the file stem in every checkout), so a refusal of `doc` passes through with its own text, and a 16-hex id is refused with the one `hex_refusal`, classed `RefusalKind::HexId` across `bridge_recoverable_error`. Pinned by cli::boxes::door::tests::box_edit_on_an_entry_with_no_catalog_row_works_in_a_main_checkout and a_stopped_checkout_writes_box_entries_that_have_no_row.
