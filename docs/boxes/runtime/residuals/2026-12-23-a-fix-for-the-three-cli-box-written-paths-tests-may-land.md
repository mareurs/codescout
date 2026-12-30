---
kind: entry
status: done
title: 'A fix for the three cli_box written_paths tests may land twice: ask_session to agy e5956d9d was never answered, 016238e89 fixed them'
closed: 2026-12-30
created: 2026-12-23
direction: code-mode
entry_kind: residual
log:
- '2026-12-23 open created codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
source: session f8aaf596, ask 543fed8d to agy e5956d9d
status_since: 2026-12-30
---

**What happened (2026-12-23):** the full gate on experiments 815708f30 was red on three `tests/cli_box.rs` tests (`a_core_write_is_recorded_as_a_call_box_row_with_its_verb`, `a_now_run_and_its_refusal_are_recorded_as_call_box_rows_with_the_verb_and_the_reason`, `an_edit_and_a_close_run_and_their_refusals_are_recorded_as_call_box_rows_with_the_verb_and_the_reason`): `ddf54e928` (session agy e5956d9d) added `written_paths` to `call:box` rows and the tests compared the whole input object. I asked that session with `ask_session` (ask 543fed8d) whether it was fixing them. The ask stayed `pending`: the session was idle and reads a question only at its next prompt. I fixed the tests anyway in `016238e89` (merged `560e2eb9b`): they split the recorded call from `written_paths` and assert the path the run wrote.

**Risk left:** agy e5956d9d may have its own fix, in a branch or a working tree not yet merged, and land it on top of `016238e89`. The result would be a merge conflict in `tests/cli_box.rs`, or two helpers that do the same.

**What to do:** when that session answers the ask (`Answer to ask 543fed8d`), or lands a change to those tests, keep one fix: `call_and_written_paths` in `tests/cli_box.rs` is the one in `experiments`. Nothing else is open in this item.

## Closed

No second fix landed: since 016238e89 experiments holds one helper, call_and_written_paths in tests/cli_box.rs (checked 2026-12-30).
