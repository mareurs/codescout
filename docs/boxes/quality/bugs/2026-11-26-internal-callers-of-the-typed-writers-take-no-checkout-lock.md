---
kind: entry
status: fixed
title: Internal callers of the typed writers take no checkout.lock, so the manual claim that every doc write holds it covers only dispatcher calls
anchors:
- src/librarian/tools/artifact.rs sha256:b49c55e7a3c72a1e384cd469bf647ff1e0541aba317d1f8b88dca6a116d52b4f
- src/librarian/tools/legibility_scan/mod.rs sha256:3c155992de164f534d22ad1f12e8fa457304e4806ecd2c8bf707c22ff15b2edb
closed: 2026-12-13
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:severity codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:unverified codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-13 open -> fixed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 edited:no_fix_commit codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 edited:unverified codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
no_fix_commit: The internal callers were removed by 9cefc5a09, aeaed7256 and 8596e56be for other reasons; no change was made for this entry, and the lock text needed none.
severity: low
status_since: 2026-12-13
unverified: No test pins that a new internal caller of a typed writer must take the lock; the two-process reproduction was not run.
---

## Summary
`Artifact::call` takes the checkout write lock (`.codescout/checkout.lock`) for every document write on an opted-in checkout (src/librarian/tools/artifact.rs:474-488). Code that calls the writer verbs directly, without the dispatcher, takes none: `legibility_scan` (create, augment, update at legibility_scan/mod.rs ~426, ~440, ~490, ~528) and `audit_doc_refs` (~1107, ~1126, ~1197), as the final whole-branch review of E7c-1 read them. The manual and the runtime guide say "every `doc` write on an opted-in checkout holds `.codescout/checkout.lock`"; that holds only for dispatcher calls. The cross-process project lock still guards the internal callers, so the exposure is a second writer in another process or session racing an internal scan write. Not reproduced; predates E7c-1 (those paths were already derived-only on an opted-in checkout).

## Symptom
None observed. Found by reading.

## Reproduction
Not run. `grep acquire_checkout_lock src` finds the call sites: artifact.rs:477 (dispatcher), cli/boxes/door.rs:82 (`set_anchors`) and tests; none in legibility_scan or audit_doc_refs.

## Root cause
The lock is taken at the dispatcher, the one place every external call passes, while the guard `derived_checkout_for_write` lives in each verb so that internal callers are refused. The lock did not move with the guard.

## Evidence
Review of branch feat/e7b2-params-refusal-20261125 (E7c-1), report "whole-branch review", architecture section, confidence medium.

## Fix
Either take the checkout lock inside the writers that take the guard (then the dispatcher stops taking it), or narrow the manual and guide sentence to "every `doc` write through the dispatcher". Decide in E7d, which owns the write path after the old catalog goes.

## Tests added
None.

## Resume
Reproduce with two processes: one running the legibility scan write, one a dispatcher `doc(update)` on the same checkout, and check whether the lock ever serialises them.

## Closed

Checked on HEAD 2026-12-13: the exposure the entry describes no longer exists, because the internal callers it names are gone.
- `legibility_scan` no longer writes: `src/librarian/tools/legibility_scan/mod.rs` has no writer call and no file write outside tests, and `librarian_call_is_write` classes it a read (`src/librarian/adapter.rs`). The backlog-tracker writes left in 9cefc5a09 (2026-11-28).
- `audit_doc_refs` no longer creates or updates a tracker: `emit_tracker` and `tracker_id` are no parameters and the audit is always a read (aeaed7256, 2026-12-03); the retired tracker writer is removed (8596e56be, 2026-12-11). Pinned by `a_default_audit_takes_no_write_lock_and_attempts_no_tracker` and `emit_tracker_and_tracker_id_are_ignored_and_no_tracker_is_attempted`.
- In production code the only callers of the typed writers' `call` are the arms of `Artifact::call`, which takes `.codescout/checkout.lock` before the match for every action `librarian_call_is_write` calls a write (`src/librarian/tools/artifact.rs`). Read from a scan of `src/` for `create|update|augment|event_create|mv|delete|link|append_entry|rekey_prefix::call(` before each file's first `#[cfg(test)]`, skipping `*_tests.rs`.
- So the sentence in `src/prompts/guides/librarian-runtime.md` ("Every `doc` write on an opted-in checkout holds `.codescout/checkout.lock` for the whole call") is true as written. No text change.

Not done: no test pins that a new internal caller of a typed writer must take the lock. The structure that allowed the gap (lock at the dispatcher, guard in each verb) is unchanged; the callers it needed are not there. The two-process reproduction of the Resume section was not run, since there is no internal writer to race. A scanner test would need the lexer in `read_door.rs` tests (`production_code`), which is private to that module.
