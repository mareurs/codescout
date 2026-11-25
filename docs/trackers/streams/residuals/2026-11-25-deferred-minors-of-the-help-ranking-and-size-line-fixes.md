---
kind: entry
status: open
title: Deferred minors of the help, ranking and size-line fixes (ea20833aa, 4d70004f4, b27a612d7)
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
status_since: 2026-11-25
---

**What is open.** Three commits of plan `docs/superpowers/plans/2026-11-25-help-ranking-and-size-line.md` passed their Opus reviews with no Critical or Important finding and left these Minor findings.

**Task 1 (`ea20833aa`, help text, ranked `related`, reachable tests).**
- The tie order of the ranked `related` list (newest first, then key ascending, from `listing::rows`) is not pinned: add `related[1] == keys[2]` and `related[2] == keys[4]` to the ranking test in `boxes.rs`.
- In a default box, an add whose `distinct_from` names two or more holders now lists them by word score, not in box order: an improvement, not pinned, not in the commit message.
- Wording: the `add` summary in `core.rs` says "the anchor matches that were filed", which reads as if this add filed the holders, and the `distinct_from` clause now trails the shared-kind case; the doc comment of `file_decision` (`decisions.rs` about 726-728) reads as if `NearDuplicate` were the related item.
- The fixture `let_findings_share_anchors` has `anchored_kinds: [finding]` only; the refusal test adds a `note` with an anchor, which a CLI add refuses earlier. Use `[finding, note]`.
- The CLI test of a shared-kind add does not assert that the second file exists.

**Task 2 (`4d70004f4`, `b27a612d7`, the size line).**
- The size line sits before the `attached:` lines in `add` and after them in `now` and `edit` (`with_files`): two orders for one line.
- Test gaps: the `edit` text test uses `starts_with`; the no-commit branch of `changed()`, `Step::NotRecorded`, a capped `add` in a batched box and any capped call with `--attach` are untested; the assertion in `tests/cli_box.rs` checks only the prefix `bytes: ` and the suffix ` of 200`, never the number.
- `close` and `edit --title/--field` print no size line (the domain carries the fields for `close`, `boxes.rs` about 1393): a one-token gate change if wanted.
- Test-only visibility widened: `FakeDoor::split`, `capped_box_k`.

**Process.** The gate caught an integration test (`tests/cli_box.rs`) that the first round of Task 2 never ran, because the brief named lib tests only. A change to a CLI answer needs `--test cli_box` in the brief and in the reviewer's checks.

**What would close it.** One small change for the first two Task 1 bullets and the file-count assertion, or a ruling that the rest stay as noted.
