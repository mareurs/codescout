---
kind: entry
status: fixed
title: The memory write-lock timeout is recognised by comparing the error's message text, so a later `.context()` silently turns the retry refusal into a plain error
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
unverified: 'Not established: that wrapping the error changes `to_string()` was not run (it is how `anyhow` documents `Error::to_string`; not measured here); that the hinted refusal works today under a real contended lock was not run (no test covers it); whether any caller other than `applied` matches the constant (the grep over `src` found none). No fix exists, so there is no regression test.'
---

## Summary

`WriteTransaction::begin` fails with a fixed message when another process holds the store's write lock for five seconds, and `applied` in `src/tools/memory/intent.rs` turns that error into a refusal that says "retry the call" by comparing `e.to_string()` with the same constant. Any `.context(...)` added to `begin`, to `guarded_section_write` or to the `map_err` between them changes the outermost message, the comparison fails, and the agent receives a plain `isError` error with no retry hint. Nothing fails at compile time or in a test.

## Symptom (Effect)

None today. With the code as it is, a contended lock gives the hinted refusal. The defect is latent: the constant is matched by text and nothing pins the match.

## Reproduction

Not reproducible as a failure today. The mechanism can be shown by wrapping the error: `anyhow::Error::to_string` returns only the outermost context, so `begin(...).context("x")` no longer equals `LOCK_TIMED_OUT`. That property of `anyhow` was not run for this file; the code lines below were re-read.

## Environment

Branch `feat/memory-intent-core-20261119` at `502a45131`, 2026-11-19. Linux, Rust workspace.

## Root cause

Re-read by the filer on 2026-11-19:

- `LOCK_TIMED_OUT` is a `&str` constant (`src/memory/write_transaction.rs:13-14`), documented as "a caller that can tell the agent to retry matches on it".
- `prepare` (`:56-66`) raises it with `bail!(LOCK_TIMED_OUT)` (`:61`) after five seconds (`:60`). Other failures in the same function carry `.context(...)` (for example `:65`, "acquire memory write lock"), which shows the habit that would wrap this one too.
- `guarded_section_write` (`src/memory/guarded.rs:113`) passes the error on with `map_err(GuardedWriteError::Failed)`, unwrapped.
- `applied` (`src/tools/memory/intent.rs:269`) compares `e.to_string() == crate::memory::LOCK_TIMED_OUT` and, on a match, returns the refusal "another process is writing this memory store; retry the call".
- No test refers to `LOCK_TIMED_OUT` (a grep over `src` on 2026-11-19 finds the four lines above and the re-export `src/memory/mod.rs:17`, no test). So the hinted refusal is not covered by a test that a wrapping would turn red.

## Evidence

The line citations above. The grep covered `src/**/*.rs` only (not `tests/` fixtures or docs); it found no test that matches on the constant.

## Hypotheses tried

None; this is read from the code. Source: Task 3 review, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored).

## Fix

`WriteTransaction::begin` (`src/memory/write_transaction.rs`) returns `LockTimedOut`, a small error type with the old message, instead of `bail!` on a text constant. `applied` (`src/tools/memory/intent.rs`) finds it with `downcast_ref::<LockTimedOut>()`, which sees through `.context(...)`. The message constant is private, so no caller can match on text again. A test-only `hold_lease` (`src/memory/write_transaction.rs`, re-exported under `cfg(test)`) lets a test make a second writer meet a contended lock. The five-second limit is unchanged and not injectable.

## Tests added

- `src/memory/write_transaction.rs`, `a_contended_lease_gives_the_typed_timeout_through_added_context`: red before the fix (`the timeout is not found through the context: a layer added later: memory write lock timed out; ...`).
- `src/tools/memory/tests/intent.rs`, `a_section_verb_on_a_store_another_writer_holds_is_a_refusal_that_says_to_retry`: passed before the fix, because the text match worked while nothing wrapped the error; it gives the retry refusal the test coverage it lacked. Mutation, 2026-11-22: with the text comparison and an error wrapped in `.context("a layer added later")` it fails (`expected a RecoverableError, got a plain error: a layer added later: memory write lock timed out; ...`), the symptom of this entry; with the typed lookup and the same wrapped error it passes.

Both tests wait out the five seconds of the limit and assert no upper bound, so a loaded host makes them slower and not red.

## Workarounds

None needed today. Until it is fixed, do not add `.context()` to the timeout path.

## Resume

None. Fixed. Related and still open: `2026-11-22-section-write-reads-and-writes-under-one-lease-fails-with` (the same five-second limit on a loaded host).

## Fix provenance

- **SHA:** 344856899 (experiments)
- **patch-id:** 095afd0075e10df650c9713978a69a235b8d090d

## References

- `src/memory/write_transaction.rs`, `src/memory/guarded.rs`, `src/tools/memory/intent.rs`
- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`
