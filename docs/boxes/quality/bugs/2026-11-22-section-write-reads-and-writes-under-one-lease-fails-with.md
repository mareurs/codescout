---
kind: entry
status: mitigated
title: '`section_write_reads_and_writes_under_one_lease` fails with "lock timed out" on a loaded host'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> mitigated codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
unverified: 'Not established: that the original test failed because of fsync stalls (the mechanism was read from the code, nothing timed the transaction); that the retrying test survives a loaded host (the flake was never reproduced, only the retry helper is tested); how often the original failed (one failure in six runs, from the report). The production limit of five seconds is unchanged.'
---

## Summary

The test `memory::guarded::tests::section_write_reads_and_writes_under_one_lease` (`src/memory/guarded.rs`) starts two threads that both want the same store's write lease. The second thread waits for the first thread's whole critical section, a 150 ms sleep plus several `sync_all` calls, against a fixed five-second lock-wait limit in production code. On a loaded host the wait passed five seconds once, `begin` returned the timeout error, and the test's `.unwrap()` failed it. It passed alone and on every rerun.

## Symptom (Effect)

Measured by the implementer of the final fix wave on 2026-11-19 (SDD report `final-fix-wave-report.md`, "Verification", read by the filer today): the default-features lane `cargo nextest run --workspace --no-fail-fast` on the final tree, first run 11926 of 11927 passed. The one failure was this test, with the message "memory write lock timed out", at 6.48 s, while every test around it took about 6 s (the host was loaded). The test alone took 0.44 s and passed, it passed in three runs of `test(memory::guarded)`, and the second full run passed 11927 of 11927.

## Reproduction

Not reproduced by the filer. The one failure above is the only observation. The wait and its limit can be read from the code; a repeatable reproduction needs the host loaded (for example the full default lane next to a second build) and was not attempted.

## Environment

Branch `feat/memory-intent-core-20261119`, final tree of the fix wave (`502a45131` is its tip), default features, a leased `target/` from `scripts/with-slot.sh`, `TMPDIR=/var/tmp/sdd-fix-wave`, a loaded host.

## Root cause

Mechanism, read by the filer on 2026-11-19 and not measured:

- The test (`src/memory/guarded.rs:195-233`) releases two threads together through a `Barrier`; each calls `guarded_section_write` with an edit closure that sleeps 150 ms (`:213`) and then appends a section, and each `.unwrap()`s the result.
- `guarded_section_write` (`:107`) calls `WriteTransaction::begin` (`:113`), which takes an exclusive file lock on `<store>/.history/write.lock` and holds it until the transaction is dropped. The second thread spins in `prepare` (`src/memory/write_transaction.rs:56-66`, one `try_lock_exclusive` per 25 ms) and returns `LOCK_TIMED_OUT` once `started.elapsed() >= 5 s` (`:60-61`).
- The first thread's critical section includes the 150 ms sleep and the transaction's file work: `sync_all` calls at `write_transaction.rs:129` (backup), `:141` (staged file), `:229` (`ensure_ignore`) and `:270` (directory sync). On a host where `fsync` calls queue behind other I/O, the sum can pass five seconds, so the second thread times out.
- The 6.48 s of the failing run fits a five-second wait plus the rest of the test; this is a consistency check, not proof that an `fsync` stall was the cause.

## Evidence

The report lines quoted in Symptom. No log of the failing run was kept beyond the report.

## Hypotheses tried

1. The test is racy in a way that loses an update. Not supported: the failure message was the lock timeout, not "Alpha was lost".
2. The five-second limit is too short for the transaction. Not tested; the limit is a production constant (`prepare`) and the transaction's own duration on an idle host is well under it.

## Fix

The test retries the timeout, in `src/memory/guarded.rs` (`retry_on_lock_timeout`, four calls at most, only for `LockTimedOut`), as a caller of the tool would, because the timeout is the designed answer to a contended lease. The limit stays five seconds in production. The options listed were: make the lock-wait limit injectable (a parameter of `prepare`) so the test can pass a generous one; or make the test tolerate the timeout (retry the call) since the production refusal is the designed answer to a contended lock. Do not widen the production limit for a test. The related bug `docs/boxes/quality/bugs/2026-11-22-the-memory-write-lock-timeout-is-recognised-by-comparing-the.md` touches the same constant.

## Tests added

In `src/memory/guarded.rs`: `a_lock_timeout_is_retried_until_the_call_succeeds` and `a_lock_timeout_is_given_up_after_the_last_attempt` (both red before, on assertions) and `an_error_that_is_not_the_lock_timeout_is_not_retried` (a guard). Two mutations of the helper (retry any error, one attempt too many) were each killed. The flake itself was not reproduced, so no test shows the original test surviving a loaded host.

## Workarounds

Rerun the test alone; it passes. In the gate, a single red of this name with "lock timed out" is this bug, not a locking defect, provided the same test passes on a rerun.

## Fix provenance

- **SHA:** 9d22d8d11 (experiments)
- **patch-id:** 1ec7c4ce078721dbc5426281b4619f4202af5c92

## Resume

Run `scripts/with-slot.sh cargo nextest run --workspace --no-default-features -E 'test(section_write_reads_and_writes_under_one_lease)'` repeatedly with the host loaded (`--retries 0`), to see how often it fails, and while it runs time the `sync_all` calls in `src/memory/write_transaction.rs` to test the fsync-stall hypothesis. Then pick the injectable limit.

## References

- `src/memory/guarded.rs`, `src/memory/write_transaction.rs`
- `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/final-fix-wave-report.md` (git-ignored; the measurement)
- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`

## Closed

Mitigated in 9d22d8d11: the test retries the lock timeout as a caller would; the production limit is unchanged and the flake was never reproduced.
