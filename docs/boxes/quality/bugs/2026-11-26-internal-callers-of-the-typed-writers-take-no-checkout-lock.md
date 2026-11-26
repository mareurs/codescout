---
kind: entry
status: open
title: Internal callers of the typed writers take no checkout.lock, so the manual claim that every doc write holds it covers only dispatcher calls
anchors:
- src/librarian/tools/artifact.rs sha256:b49c55e7a3c72a1e384cd469bf647ff1e0541aba317d1f8b88dca6a116d52b4f
- src/librarian/tools/legibility_scan/mod.rs sha256:3c155992de164f534d22ad1f12e8fa457304e4806ecd2c8bf707c22ff15b2edb
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:severity codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:unverified codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-11-26
unverified: internal callers racing a second process was not reproduced; the gap is read from the code only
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
