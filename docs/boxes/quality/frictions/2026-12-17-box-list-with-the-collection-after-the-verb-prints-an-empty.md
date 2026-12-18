---
kind: entry
status: fixed-verified
title: 'box list with the collection after the verb prints an empty root list and only a ''note: ignored'' line'
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-18
tool: box
---

Fixed on branch `fix/friction-wave-1`, commit 9c0e696a2, merged into experiments at f4838ecca (2026-12-17). `box list <collection>` now lists that collection and notes how it read the call. Test: `cli::boxes::tests::list_with_the_collection_after_the_verb_lists_that_collection`. Not yet re-measured with scripts/friction-probe.py.

## Closed

Replayed 2026-12-18 on the installed binary: `codescout box list quality/frictions` lists the entries of the collection (the first row is 2026-11-10-usage-db-cannot-show-what-the-agent-saw) and no longer prints an empty root view.
