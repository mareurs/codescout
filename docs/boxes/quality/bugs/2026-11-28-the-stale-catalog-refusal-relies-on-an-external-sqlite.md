---
kind: entry
status: open
title: The stale catalog refusal relies on an external SQLite parser
anchors:
- src/librarian/derived/old_catalog.rs sha256:aa5b36880bbdd39c5d636514802f17c1d2dbc94cb3555a49b8605b06b4788b84
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: medium
status_since: 2026-11-28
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

## Resume
Verify the remaining refusal with an orphan WAL and journal. Keep the source catalog safe while recovering a readable snapshot.
