---
kind: entry
status: done
title: Deferred minors of the help, ranking and size-line fixes (ea20833aa, 4d70004f4, b27a612d7)
closed: 2026-11-27
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
status_since: 2026-11-27
---

**What is open.** Three commits of plan `docs/superpowers/plans/2026-11-25-help-ranking-and-size-line.md` passed their Opus reviews with no Critical or Important finding and left these Minor findings.

**Task 1 (`ea20833aa`, help text, ranked `related`, reachable tests).**
- Done in `147917bf1` and `b18c1509b`: the tie order of the ranked `related` list is pinned (`related[1] == keys[2]`, `related[2] == keys[4]`: key ascending, not newest first); the fixture `let_findings_share_anchors` lists `note` in `anchored_kinds`; the CLI shared-kind add test asserts the second file exists; the `add` summary in `core.rs` and the doc comment of `file_decision` are reworded.
- Open: in a default box, an add whose `distinct_from` names two or more holders lists them by word score, not in box order: an improvement, not pinned by a test.

**Task 2 (`4d70004f4`, `b27a612d7`, the size line).**
- Done in `b18c1509b`: the size line follows the key before the `attached:` lines in `add`, `now` and `edit`, with a test for `edit --attach` in a capped box.
- Test gaps, open: the `edit` text test uses `starts_with`; the no-commit branch of `changed()`, `Step::NotRecorded`, a capped `add` in a batched box and a capped `add --attach` are untested; the assertion in `tests/cli_box.rs` checks only the prefix `bytes: ` and the suffix ` of 200`, never the number.
- `close` and `edit --title/--field` print no size line (the domain carries the fields for `close`, `boxes.rs` about 1393): a one-token gate change if wanted.
- Test-only visibility widened: `FakeDoor::split`, `capped_box_k`.

**Process.** The gate caught an integration test (`tests/cli_box.rs`) that the first round of Task 2 never ran, because the brief named lib tests only. A change to a CLI answer needs `--test cli_box` in the brief and in the reviewer's checks.

**What would close it.** The test gaps of Task 2 and the one unpinned `distinct_from` ordering, or a ruling that they stay as noted; the `close` and `edit --title/--field` size line and the widened test visibility need a ruling.

## Closed

Done in 4b5f4ffd0: the test gaps of Task 2 and the distinct_from order are pinned (each mutation was caught). Rulings: close and edit --title/--field print no size line, because a close ends the writes and a field edit leaves the body as the last body write measured it; the pub(super) test helpers stay, as every other FakeDoor method.
