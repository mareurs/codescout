---
id: '53524d499bad1938'
kind: bug
status: open
title: The memory write-lock timeout is recognised by comparing the error's message text, so a later `.context()` silently turns the retry refusal into a plain error
owners:
- marius
tags:
- cluster/gate-keyed-on-unobservable-event
opened: 2026-11-19
severity: low
unverified: 'Not established: that wrapping the error changes `to_string()` was not run (it is how `anyhow` documents `Error::to_string`; not measured here); that the hinted refusal works today under a real contended lock was not run (no test covers it); whether any caller other than `applied` matches the constant (the grep over `src` found none). No fix exists, so there is no regression test.'
---

# BUG: the memory write-lock timeout is recognised by comparing the error's message text, so a later `.context()` silently turns the retry refusal into a plain error

## Summary

`WriteTransaction::begin` fails with a fixed message when another process holds the store's write lock for five seconds, and `applied` in `src/tools/memory/intent.rs` turns that error into a refusal that says "retry the call" by comparing `e.to_string()` with the same constant. Any `.context(...)` added to `begin`, to `guarded_section_write` or to the `map_err` between them changes the outermost message, the comparison fails, and the agent receives a plain `isError` error with no retry hint. Nothing fails at compile time or in a test.

## Class fit

The branch that decides "this is the lock timeout, tell the agent to retry" does not observe the event; it observes a proxy, the text of the error's outermost message, and the proxy stops matching without any error when the error is wrapped, so the call falls through to the generic path and returns a plausible answer. That is the trait of this class: a gate keyed on a proxy for an event it cannot see, which fails silently. It is a loose fit: the event here is inside the process, and the proxy is a string, not a flag or a stamp; it differs from the class's other members in that the miss changes the answer's kind (hinted refusal versus plain error), not its value.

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

Not started. A typed error would pin it: a small error type (for example `MemoryLockTimedOut`) returned by `prepare`, found in `applied` by `downcast_ref` through the context chain, plus a test that contends the lock and asserts the hinted refusal. `downcast_ref` on an `anyhow::Error` sees through `.context(...)`, which is the point.

## Tests added

None. The bug is open.

## Workarounds

None needed today. Until it is fixed, do not add `.context()` to the timeout path.

## Resume

Add a test that holds the lease from a second `WriteTransaction` in a thread, calls a section verb, and asserts the answer is the refusal with the retry hint (note that this takes the five seconds of the limit, or needs the limit made injectable). Then introduce the typed error. Check `docs/issues/2026-11-19-section-write-reads-and-writes-under-one-lease-fails-with-lock-timed-out-on-a-loaded-host.md` first: it concerns the same limit.

## References

- `src/memory/write_transaction.rs`, `src/memory/guarded.rs`, `src/tools/memory/intent.rs`
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
