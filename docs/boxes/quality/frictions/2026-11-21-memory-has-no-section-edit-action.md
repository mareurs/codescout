---
kind: entry
status: fixed-verified
title: '`memory` has no section-edit action'
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-28
tool: memory
---

**Observed:** 1 sequence, 6 calls for one edit (rows 294827 to 294839)

**Why it waits:** One sequence.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

memory now has add, edit and drop on one topic section. The schema enum at tools/memory/mod.rs:1211 lists them, intent.rs topic_verb maps them, and memory/intent/text.rs append_to_section, edit_in_section and drop_section apply them. Landed in f974fe939 and 4ec552325 (2026-11-19). Tests: the_schema_advertises_the_ten_intent_actions_in_order and topic_actions_work_without_a_doc_tool.
