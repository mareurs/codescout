---
kind: entry
status: open
title: 'end leaves the catalog rows of a moved stream behind: re-key them in the verb instead of printing one graft per file'
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
status_since: 2026-11-22
---

`codescout box <key> end` renames the stream folder. The artifact id is `sha256(absolute path)`, so after the rename a reindex makes new empty rows at the new paths and the old rows keep the events, links and vectors. `end` says so and counts the rows with events; the operator then grafts each file by hand (`doc(action="graft", from_id, into_id)`, `force=true` to apply).

**Measured 2026-11-22:** 74 catalogued artifacts under `docs/trackers/streams/` carry 71 events; ending `residuals` (64 files) leaves about 64 grafts. Three tracked files cite stream-entry hex ids (albert-feedback-state memory, two bug and horizon entries) and the rename silently breaks those citations.

**Fix named by the Opus review of Task 4:** keep the atomic folder rename; then, under the same write lock and with the context `end` already holds, re-key each moved file's row with the steps `src/librarian/tools/mv.rs` uses (upsert the new path-derived id, re-file the vectors, `graft_rows` old to new), factored out of `mv.rs::call` into one function both callers share; report any file that could not be re-keyed and the files that cite an old id. Doing N door moves instead would split a stream across two folders if one fails.

**Not done because:** it changes shared code in `mv.rs`, which no verb of this plan owns; the operator decides whether `end` waits for it. Plan: `docs/superpowers/plans/2026-11-22-box-promote-and-end.md`, `## Outcome`.
