---
kind: entry
status: done
title: 'revisit_when: the doc comment of TABLE_COLUMNS says it lists every serialised key of EntryRow, but revisit_when is left out'
closed: 2026-12-18
created: 2026-12-18
direction: box
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> done codescout:53442150-b8fe-42da-8e11-5db8672645c2'
source: final review of revisit-when (merged 7038fa19e)
status_since: 2026-12-18
---

`src/librarian/lifecycle/schema.rs:441`: "The serialised keys of [`super::table::EntryRow`], in row order." `EntryRow` has carried `revisit_when` since `7038fa19e`, with `skip_serializing_if = "Option::is_none"`, so the key appears only on an event wait. `TABLE_COLUMNS` does not list it. `table_columns_match_the_serialised_row` (`table.rs:348`) still passes, because its row has no phrase.

Also: the row's `revisit_by` is now the computed date (`entry::revisit_date`), not only the written one. The derived catalog (`entry_doc.revisit_by`) still holds the written date only (Task 5 was skipped: no reader).

No behaviour is wrong today: `revisit_when` is in `RESERVED`, so no declared field can take the name. Done when the comment says that `revisit_when` is serialised only when present (or the list holds it and the test covers a row with a phrase), and says that `revisit_by` is the computed date.

## Closed

Fixed: the doc comment of TABLE_COLUMNS now says which keys EntryRow always serialises, that revisit_by is the due date and why revisit_when is left out.
