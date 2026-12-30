---
kind: entry
status: open
title: Four remaining fan-out tests in find_semantic_derived and doctor/population race a real deadline
claimed_by: 34d1837d
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: fanout-load-tests
status_since: 2026-12-30
---

Identified during `fanout-load-tests` (`6ef84e233`, commit `8725e56f6`), read and not reproduced yet: four more tests of the same real-clock deadline race class sit outside the four files converted there:
- `src/librarian/tools/find_semantic_derived.rs`:
  - `a_member_past_the_deadline_is_pending_and_left_out`
  - `members_whose_queries_block_a_thread_are_asked_concurrently`
  - `a_member_blocking_a_thread_past_the_deadline_is_pending_and_the_other_answers`
- `src/librarian/tools/doctor/population.rs`:
  - `a_member_git_has_not_read_by_the_deadline_is_planned_late`

**Next step:** Convert all four to use the new `crate::librarian::derived::fanout::held` paused-clock test harness introduced in `8725e56f6`.
