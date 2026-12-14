---
id: e620f5f67712182b
kind: bug
status: wontfix
title: 'Lifecycle create checks key uniqueness, then writes: two parallel creates in different collections can share a key'
tags:
- cluster/unclassified
closed: 2026-11-17
opened: 2026-11-14
severity: low
unverified: Reproduction not run. The race is read from the code by two reviewers; no test shows two parallel creates both passing.
---

# BUG: entry and collection create check key uniqueness, then write: two concurrent creates in different collections can both pass

## Summary

`doc(create)` in entry mode and in collection mode refuses a key that another document already holds, but it checks first and writes after. Two creates that run at the same time, `ledgers/k` and `streams/k`, can both pass the check and write two documents with one key. Found by the Task 8 review and the whole-branch review of lifecycle tools part 1; code is on `integration/identity-lifecycle-20261114` (`18e0ad3c2`), not yet on `experiments`.

## Class fit

No reserved class matches: this is a check-then-act race on a document key, in a new write path, and not a stale claim, a gate gap or a tool-output defect. `cluster/unclassified` is used so the counts that promotion reads are not bent.

## Symptom (Effect)

Two documents with the same key exist after two parallel creates. The doctor can see the duplicate afterwards (duplicate key problem). No file and no row is lost. Nothing refuses the second create at write time.

## Reproduction

Unverified, not run. Reasoning from the code: `check_key` (`src/librarian/tools/create_lifecycle.rs`, called near lines 458-463 in collection mode and in entry mode) reads the key space, and the exclusive create in `create.rs` (`insert_and_create_exclusive_with`) guards only the one path it writes. A second create with the same key in another collection writes a different path, so the exclusive create does not stop it.

## Environment

Branch `integration/identity-lifecycle-20261114` at `18e0ad3c2`. Not on `experiments`.

## Root cause

The premise is false for every caller. `entry_mode` and `collection_mode` have one caller each (`create.rs`, the `doc` tool's `create` action). `doc(action="create")` is a write call: `adapter.rs` `is_write` returns true for every advertised `doc` action that is not a read, and the test `an_unadvertised_or_missing_doc_action_is_not_a_write_and_every_advertised_one_keeps_its_answer` pins that (55 adapter tests pass, run 2026-11-17). `CodeScoutServer::acquire_write_guard_if_writing` (`src/server.rs`) then takes the in-process async mutex and the `.codescout/write.lock` flock before the tool body runs, and holds both until the call ends. Two creates in one checkout therefore run one after the other, and the second `check_key` sees the first file. Two checkouts have two key spaces, so they cannot clash.

Residual gap, not worth a fix: a create with `repo` naming a root other than the locked project's root, from two sessions whose active projects differ, holds two different locks. `repo` is a legacy argument.

## Evidence

- Task 8 review (ledger line "key uniqueness is check-then-write").
- Whole-branch review, deferred-minor triage (c): parked, "no file or row is lost".

## Hypotheses tried

None run.

## Fix

Not started. Options: hold the catalog lock across the key check and the write (the exclusive create already holds it from insert to take-back, so the key check may fit inside), or re-check the key after the write and take the new file back when it clashes.

## Tests added

N/A: no fix yet.

## Workarounds

Run the doctor after parallel creates. It reports duplicate keys.

## Resume

Closed `wontfix` on 2026-11-17: the check and the write already run under the write gate. Reopen only with a captured pair of creates that both passed.

## References

- docs/trackers/tracker-organization-session-log.md (F-4, F-5, W-5)
- docs/superpowers/plans/2026-11-14-tracker-lifecycle-tools-part-1.md (Task 8)
