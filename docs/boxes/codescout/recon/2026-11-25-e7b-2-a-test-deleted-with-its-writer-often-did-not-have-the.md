---
kind: entry
status: open
title: 'e7b-2: a test deleted with its writer often did not have the writer as its subject'
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**What happened:** the whole-branch review of E7b-2 sampled 10 tests deleted together with the params writers. Five were not covered elsewhere: prose-path `snapshot_anchor` deferral (a mutation of `resolve_row_anchor` passed 439 tests), merge-without-augmentation refusals, `params_schema` validation, the `Authored::Only` refusal. Those tests seeded their state through a params write, so they were deleted with it, though their subject (the augment code) lives on.

**What I did:** one fix wave restored 7 tests, seeding rows through `augmentation::upsert`, one mutation per behaviour.

**Worth keeping:** when a task deletes a writer, list the tests that CALL it, then ask for each what its subject is; a test that only used the writer as a fixture must be converted, not deleted. The implementer's deleted-test list is the input for that check, and the task brief should ask for it.
