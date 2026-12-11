---
kind: entry
status: open
title: 'Box skeleton: review findings deferred at the merge (R1-R4 and eight Minors)'
created: 2026-11-24
entry_kind: residual
log:
- '2026-11-24 open created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
- '2026-11-25 edited:topics codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
topics:
- box-templates
---

Merged 2e3a33c52 (branch feat/box-skeleton-20261124, tip 9ac380dc3) on the operator's word, with the follow-up not done. The gate on 9ac380dc3 was red on one inherited test (every_ledger_append_entry_recipe_is_one_the_code_accepts, fixed upstream in 1c154ef35); the gate on the merged tree is the next entry of the handoff.

Re-checked on 2026-12-11 against the code of `experiments` (9a8ba6483 is in HEAD). The four re-review findings are closed; the minors below stay open, with the place read on that day. None changes what a user sees except M5.

Closed (9a8ba6483, merged 566b1d0c5):
- R1: the add line carries `-f` under an ignored folder (`src/cli/boxes/skeleton.rs:86-96`).
- R2: the test for a worktree that has the skeleton while main lacks it on disk exists, with a mutation comment that is true (`tests/cli_box.rs:12533`).
- R3: the test for a main checkout with one of the two parts exists (`skeleton.rs:642`).
- R4: the worktree line says the skeleton step makes nothing (`skeleton.rs:138,142`).

Open minors, from the task reviews:
- M3: the worktree test (`cli_box.rs:12489`) asserts the end of the line (`ends_with` the `--project <main>` call), not the whole line.
- M4: `skeleton.rs` has no check for a symlinked `.codescout`; a link is followed.
- M5: `skeleton.rs:185-188` reads `refusal.wrote` and `refusal.reason` only; `Refusal.key_space_hint` is dropped from the ledger line. This is the one that costs the agent information.
- M6a: the Missing predicate (`NotFound | BadKey`) is written twice, at `src/cli/boxes/open.rs:941` and `open.rs:951`.
- M6b: the root ledger loads twice per bare call: `load_collection_lenient(root, ROOT_LEDGER)` at `open.rs:922` and in `root_ledger_is_missing` at `open.rs:950`. One function would close M6a and M6b together.
- M7: a ledger that can never be made (refused checkout) costs an open_ctx on every bare call. Measured 2026-11-25, isolated state, 3 runs: 0.093 s against 0.061 s for a healthy call, so about 30 ms. The claimed 5 s write-lock wait needs a peer holding the lock at that moment and was not reproduced. No fix wanted. Not measured again on 2026-12-11.
- N4: the tests take the skeleton lines with `skeleton_lines` and assert their order among themselves (`cli_box.rs:12378`), not where they sit in the view.
- N6: `two_skeleton_calls_at_once_leave_one_valid_skeleton` (`cli_box.rs:12688`) runs two real processes and asserts exactly one `made` line, valid files and a clean `check`. It is not deterministic: it does not prove that the race was reached.

Also: the first bare call that makes the ledger writes one call:doc usage row through the door, as box new does. claude-plugins c98b1ba already made the export skill show the skeleton lines.
