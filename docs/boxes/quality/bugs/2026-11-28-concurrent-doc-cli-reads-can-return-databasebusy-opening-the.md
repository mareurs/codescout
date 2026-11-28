---
kind: entry
status: open
title: Concurrent doc CLI reads can return DatabaseBusy opening the derived index
anchors:
- tests/cli_call.rs sha256:cf666b4290b8d62932e5645f776fc7e669daa215ac19c6bfd03afeb762d73538
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
status_since: 2026-11-28
---

## Summary

Eight simultaneous `codescout call doc get` processes can return exit 1 even though the derived catalog was populated before the reads. The failure is in opening the derived index, before the usage-row assertion.

## Symptom

The failed child prints JSON with `"ok": false` and `"the derived index of this checkout cannot be opened: .codescout/derived.db cannot be opened: DatabaseBusy"`. Its stderr was empty.

## Reproduction

The full gate on 1004c8e674591f89970f78d180cd1ae60619db14, based on 9f912bdd9d85c228715f2dbbf46a39fe5d538ae1, failed the default lane's `eight_doors_at_once_answer_and_every_row_is_written_or_reported`. An earlier full gate also failed the same test. To see the text, temporarily print failed child stdout/stderr at the status assertion, then run `cargo nextest run --test cli_call --stress-count 30 --no-fail-fast -E 'test(eight_doors_at_once_answer_and_every_row_is_written_or_reported)'` in a leased build slot.

## Root cause

Concurrent first opens race while converting the freshly created derived index from rollback journaling to WAL. `src/librarian/derived/schema.rs::configure_and_init` sets `busy_timeout` to 5,000 ms, initializes the schema, and then runs `PRAGMA journal_mode=WAL`. The schema transaction and the journal-mode transition are separate.

A failing `fcntl` requests an upgrade to SQLite's RESERVED lock on the main file, byte 1073741825. It gets `EAGAIN` under `sqlite3PagerBegin → sqlite3BtreeBeginTrans → sqlite3BtreeSetVersion`, SQLite's journal-mode transition. Another child held that byte and created the WAL. SQLite can deliberately return `SQLITE_BUSY` without calling the busy handler on a read-lock upgrade that could deadlock. See [SQLite's busy handler](https://sqlite.org/c3ref/busy_handler.html) and [WAL lock rules](https://sqlite.org/walformat.html#operations_that_require_locks_and_which_locks_those_operations_use). The error leaves `open_fresh_body` via the open-refusal branch, before checking freshness or querying the document.

## Evidence

- The original diagnostic stress run completed 30 iterations, with 29 passes and one failure. The temporary test assertion was removed.
- In a fresh, opted-in checkout, the CLI spec create left `.codescout/derived.db` absent. With eight concurrent reads, one syscall trace had two `DatabaseBusy` replies, and its winner first created `derived.db-wal` after those replies. A separate stack-trace run had two failed replies whose final lock failures were in `sqlite3BtreeSetVersion`.
- With the populated fixture placed in DELETE mode and a second connection holding a read transaction, the CLI failed after 5,122 ms. After releasing that reader, the same call succeeded and switched to WAL. Repeating the call with a read transaction held in WAL mode succeeded.
- A separate untraced comparison observed zero failures in 60 runs of eight reads on fresh checkouts and zero in 60 runs after one priming read. It did not reproduce the original failure rate.

## Resume

Keep the current schema/refusal checks and address the one-time journal-mode transition under process contention. A regression test should force the conflicting startup condition and verify bounded contention handling as well as successful subsequent opens.
