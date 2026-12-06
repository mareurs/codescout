---
kind: entry
status: wontfix
title: The stale catalog refusal relies on an external SQLite parser
anchors:
- src/librarian/derived/old_catalog.rs sha256:aa5b36880bbdd39c5d636514802f17c1d2dbc94cb3555a49b8605b06b4788b84
closed: 2026-12-06
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-12-06 landed -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: medium
status_since: 2026-12-06
---

## Summary
A stale or incomplete set of legacy SQLite side files can make cutover recommend a SQLite client that is unavailable or cannot read the schema.

## Symptom
`malformed database schema (audit_artifact_update) - parser stack overflow`.

## Reproduction
Windows report used Python SQLite 3.45.1 after the suggested `sqlite3` was unavailable. Still reproduce the remaining side-file refusal against current HEAD.

## Root cause
`4c81a3e0c` snapshots WAL catalogs with both side files through bundled SQLite. `open_old_immutable` still routes other side files to `SIDE_FILE_REFUSAL`, which prescribes an external `sqlite3`.

## Evidence
Windows report `5eee095db`, section 6. The observed schema parser failure came from Python SQLite, not the bundled SQLite.

## Fix
Use the bundled SQLite snapshot reader for WAL catalogs with a WAL even when shared memory is absent. The refusal for unsupported side files now directs recovery on a copy with a compatible client.

## Tests added
`plan_reads_a_wal_catalog_whose_shared_memory_file_is_missing` reads a committed WAL-only event and confirms the source database and WAL bytes are unchanged.

## Resume
Verify with the reported Windows catalog. A non-empty rollback journal still requires recovery on a copy.

## Fix provenance

- **SHA:** `1668e3b278cd17ef3191b0e676c012a2b5b305cb` (`bug/copilot-cli-handshake-and-migration-frictions`)
- **patch-id:** `6bbc666500f316d98ecb86aa482bb9df30d65434`

## Closed

The fix landed in `1668e3b27` but was never confirmed on the original catalog; `derived/old_catalog.rs` and `cutover` are deleted on branch e8-6 (`d61a68179`), so no command opens an old catalog any more.
