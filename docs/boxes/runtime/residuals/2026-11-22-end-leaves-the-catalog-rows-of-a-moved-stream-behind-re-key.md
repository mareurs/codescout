---
kind: entry
status: dropped
title: 'end on a checkout that is not opted in leaves the catalog rows of a moved stream behind: the re-key in the verb serves only that arm'
closed: 2026-11-25
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-24 edited:title codescout:0f3e4e37-cd57-4998-b432-92250011c889'
- '2026-11-25 open -> dropped codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-25
---

`codescout box <key> end` renames the stream folder. The artifact id is `sha256(absolute path)`, so after the rename a reindex makes new empty rows at the new paths and the old rows keep the events, links and vectors. `end` says so and counts the rows with events; the operator then grafts each file by hand (`doc(action="graft", from_id, into_id)`, `force=true` to apply).

**Measured 2026-11-22:** 74 catalogued artifacts under `docs/trackers/streams/` carry 71 events; ending `residuals` (64 files) leaves about 64 grafts. Three tracked files cite stream-entry hex ids (albert-feedback-state memory, two bug and horizon entries) and the rename silently breaks those citations.

**Fix named by the Opus review of Task 4:** keep the atomic folder rename; then, under the same write lock and with the context `end` already holds, re-key each moved file's row with the steps `src/librarian/tools/mv.rs` uses (upsert the new path-derived id, re-file the vectors, `graft_rows` old to new), factored out of `mv.rs::call` into one function both callers share; report any file that could not be re-keyed and the files that cite an old id. Doing N door moves instead would split a stream across two folders if one fails.

**Not done because:** it changes shared code in `mv.rs`, which no verb of this plan owns; the operator decides whether `end` waits for it.

**Checked 2026-11-23, before any code was written: the plan collides with E6a.** The worktree `.worktrees/e6a-derived-writes-20261123` (plan `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md`, Task 4, commits `54703e85b` and `b06c91d15`) already rewrites `catalog_counts`, `answer`, `CATALOG_STEP` and `CATALOG_UNREADABLE` in `src/cli/boxes/end.rs` (about +562 -26 lines against its merge-base). Its ruling R8 says `box end` on an opted-in checkout drops the reindex step, names no `doc(graft)` step, and leaves the typed events under the id of the old path "until events have a file home"; a test of that branch fails if a graft from the old id becomes possible. Its ruling R14 keeps `move`, `graft` and `rekey_prefix` on the old rows until E7 and E8. So the re-key described above still serves a checkout that is not opted in, and it would undo R8 on one that is.

**Not known:** whether this checkout is opted in, and whether a reader of the derived index would find events that were re-keyed to the new path id. Ask the owner of E6a (Task 7 or a later slice) before work starts, and start after E6a lands on `experiments`.

**Measured 2026-11-23 for the citation scan of that work:** one `git grep --untracked -l -z -F -e <id>` over this checkout (7201 tracked files) took 0.12 s; 64 such scans in sequence would take about 7.7 s (computed, not run); one `git grep` with 64 `-e` patterns took 0.46 s (run once). `git grep -o -z -F` with several `-e` prints `<path>NUL<match>NL`, so one pass gives the pairs (file, old id). The timing is one machine under no special load and one run of the 64-pattern case. Plan: `docs/superpowers/plans/2026-11-22-box-promote-and-end.md`, `## Outcome`.

## Now

**Checked 2026-11-24 at the bytes.** E6a Task 4 and Task 5 are on `experiments` (`54703e85b` and `b06c91d15` are ancestors of `HEAD`). `end` has two arms, chosen by `derived_writes_open`, which reads the opt-in from the committed `.gitignore`. This checkout is opted in (the committed `.gitignore` holds `/.codescout/derived.db*` and `.codescout/derived.db` exists), so here `end` takes the typed-events arm of R8: no reindex step and no graft step. I did not run `end`, and the rollback switch `derived_writes_off` would force the old arm.

The re-key described above therefore serves only a checkout that is not opted in, and no checkout of this repository is one. It would also undo R8 and fail the test `doc_graft_from_the_old_id_to_the_new_path_refuses_on_a_derived_checkout`. Decision of 2026-11-24 (operator, on the recommendation to write no code): do not build the re-key now. What stays broken on an opted-in checkout is filed as [[2026-11-24-after-box-end-typed-events-and-cited-hex-ids-stay-under-the]]. This entry stays open for the old arm only: close it as `wontfix` when the old arm is removed, or reopen the work if a checkout that is not opted in needs `end`.

## Closed

The premise is gone. After `b871a93d5` (fix `03cb4e1a2`) `box <key> end` moves no file: a stream stays in `docs/boxes/<box>/<collection>/` and `end` writes `ended:` in its readme (`src/cli/boxes/end.rs`, `ended`). The only removal is `release_folders`: the verb copy and the state folder. No path changes, so no catalogue row, event or vector is orphaned and no graft is needed. Checked in the code on 2026-11-25; `end` was not run on a real stream.
