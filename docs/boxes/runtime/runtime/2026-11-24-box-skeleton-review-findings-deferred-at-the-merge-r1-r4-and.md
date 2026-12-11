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

Re-checked on 2026-12-11 against the code of `experiments` (9a8ba6483 is in HEAD). The four re-review findings are closed. Four minors (M3, M5, M6a, N4) were fixed the same day; M6b, M4, M7 and N6 stay open, with the place read on that day. Only M5 changes what an agent sees: the remedy appears in the rare refusal that names a template file of the repository.

Closed (9a8ba6483, merged 566b1d0c5):
- R1: the add line carries `-f` under an ignored folder (`src/cli/boxes/skeleton.rs:86-96`).
- R2: the test for a worktree that has the skeleton while main lacks it on disk exists, with a mutation comment that is true (`tests/cli_box.rs:12533`).
- R3: the test for a main checkout with one of the two parts exists (`skeleton.rs:642`).
- R4: the worktree line says the skeleton step makes nothing (`skeleton.rs:138,142`).

Fixed on 2026-12-11 on the branch `box-skeleton-minors` (not merged when this was written):
- M3: the worktree test asserts the whole line, not its end. A mutant that changes the start of the line passed the old test and fails the new one.
- M5: the skeleton line says the key-space remedy when `Refusal.key_space_hint` is true, as `box new` does (`ensure_says_the_key_space_remedy_when_the_refusal_carries_it`).
- M6a: one predicate, `CollectionLoadError::is_missing`, replaces `NotFound | BadKey` at four places (`open.rs` three times, `read.rs` once; the note said two).
- N4: the first-call test asserts that the skeleton lines come after the `state:` line of the view and end the output.

Open minors:
- M6b: not closed, and the note was wrong that one function closes it. The two loads of the root ledger are in two stages of one call. The skeleton step reads it to decide what to make (`skeleton.rs:128`); the view reads it again to build the hot view (`open.rs:922`), because the step may have made it in between. Passing one load through needs a changed signature across `open_root_in` and `mod.rs`. Cost not measured on 2026-12-11.
- M4: `skeleton.rs` has no check for a symlinked `.codescout`; a link is followed. Not verified on 2026-12-11.
- M7: a ledger that can never be made (refused checkout) costs an open_ctx on every bare call. Measured 2026-11-25, isolated state, 3 runs: 0.093 s against 0.061 s for a healthy call, so about 30 ms. No fix wanted. Not measured again.
- N6: `two_skeleton_calls_at_once_leave_one_valid_skeleton` runs two real processes and asserts exactly one `made` line, valid files and a clean `check`. It is not deterministic: it does not prove that the race was reached. No fix wanted.

Also: the first bare call that makes the ledger writes one call:doc usage row through the door, as box new does. claude-plugins c98b1ba already made the export skill show the skeleton lines.
