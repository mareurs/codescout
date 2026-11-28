---
kind: entry
status: fixed
title: A document write on an opted-in checkout leaves .codescout/checkout.lock and its holder untracked, because activation ignores only write.lock
anchors:
- src/memory/mod.rs#IGNORED_AT_ACTIVATION sha256:fc5698385ff7d4c816a314290a4a855682e09ab34f2f129e8c1614d33f8752ed
- src/agent/write_guard.rs sha256:8fd83883e6903d8e16ddea5e88f4ab52f71236f24dccea8656bc733ee285c41d
closed: 2026-11-28
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:severity codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 edited:unverified codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
unverified: end-to-end git status in a fresh repository after a first doc(create) not run; the gap is read from the code only
---

## Summary
Every document write on an opted-in checkout takes the checkout lock (`.codescout/checkout.lock`, `.codescout/checkout.lock.holder`, E6b-R22). Activation adds only `write.lock` and `write.lock.holder` to the root `.gitignore`, and the opt-in line `/.codescout/derived.db*` does not match the checkout lock. A user's first write therefore shows two untracked files in `git status`. Found in the review of E7c-1 Task 6, which routes every `create` through an opted-in checkout, so more users reach it.

## Symptom
Two untracked files, `.codescout/checkout.lock` and `.codescout/checkout.lock.holder`, after the first write in a repository that gained its ignore lines only from activation.

## Reproduction
Not run end to end (see `unverified`). Read from code at `git rev-parse HEAD` = 671753da3 (main checkout; the worktree branch adds no change here): `src/memory/mod.rs` `IGNORED_AT_ACTIVATION` lists six names and none is `checkout.lock*`; `src/agent/write_guard.rs` `acquire_checkout_lock` creates both files. This repository avoids the symptom only through its own `.gitignore` lines 147-148. Test fixtures hide it: `create_derived_tests.rs` `tree_listing` skips `checkout.lock*`, and the CLI fixtures ignore through `.git/info/exclude`.

## Root cause
`IGNORED_AT_ACTIVATION` (src/memory/mod.rs:54-61) was written before the checkout lock existed and was not extended when `LockFile::Checkout` was added (write_guard.rs:213-237).

## Evidence
`codescout box bugs find "checkout.lock" --all` finds no entry for this. The same class as residual `2026-11-21-a-make-in-a-fresh-repository-leaves-codescout-write-lock-and`, which added the write lock names.

## Fix
Add `.codescout/checkout.lock` and `.codescout/checkout.lock.holder` to `IGNORED_AT_ACTIVATION` and pin both with the test that pins the existing four. Update the doc comment with the new names.

## Tests added
None yet.

## Resume
Reproduce in a scratch repository (init, activate, opt in, one `doc(create)`, `git status`), then apply the fix above.

## Closed

Fixed in 6159ca647 (patch-id 4b49bea506c2) on experiments, reviewed by an Opus reviewer and green in the gate: All three items fixed in one commit.  1. checkout.lock: IGNORED_AT_ACTIVATION is now [&str; 8] and adds .codescout/checkout.lock and .codescout/checkout.lock.holder. The three pinning tests in src/memory/mod.rs are updated, and the loop test is the proof (both names must appear exactly once). I did 
