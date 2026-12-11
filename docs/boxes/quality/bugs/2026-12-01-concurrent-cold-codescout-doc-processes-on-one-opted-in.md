---
kind: entry
status: fixed
title: concurrent cold `codescout doc` processes on one opted-in checkout each build the whole index, and one that waits past 5 s for the write lock exits 1 with `database is locked`
closed: 2026-12-11
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-11 landed -> fixed codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
severity: med
status_since: 2026-12-11
---

## Summary
When the CLI reads the derived index (E4c-1 Task 4) and several processes start on one checkout that has no `derived.db`, each builds the full index on its own and then waits for the one write lock. A process that waits longer than the 5 s busy timeout exits 1 with `database is locked` and prints no answer. Measured on this repository, release build: no failure in 25 runs of 2 or 3 processes; at 5 processes, 3 of 15 runs had one failed process (3 of 75 processes); at 8 processes, 2 of 2 runs had 3 of 8 processes fail. Dev build (the build the tests use): no failure in 3 runs of 3 processes; at 5 processes, 3 of 3 runs had 2 of 5 processes fail. So the failure is a matter of chance from 5 processes in a release build and likely from 5 in a dev build, and the more processes there are the more of them fail (Evidence has the table). A hook that runs the CLI on a fresh checkout, or a test harness that runs many CLI processes in a checkout, can hit it. A repeat call succeeds, because the index exists by then.

## Symptom (Effect)
One process of N exits 1, stdout empty, after about the build time plus 5 s:

```
2026-11-19T19:37:24.089061Z  WARN codescout::librarian::tools::get_derived: reading the derived index of this checkout failed: database is locked: Error code 5: database is locked
Error: the derived index of this checkout could not be read: database is locked
```

The other processes of the same run exit 0 with a full answer.

## Reproduction
Commit `208c90850` on `feat/e4c-consumers-20261119` (E4c-1 Task 4; the derived-index code is the same as at `f52189046`). In a `/dev/shm` clone of this repository (about 10,500 commits, 6,800 tracked files) with the `.gitignore` line `/.codescout/derived.db*` committed:

```
cargo build --release          # in the clone
rm -f .codescout/derived.db*   # no index
# start N copies at once, each with its own LIBRARIAN_DB, LIBRARIAN_WORKSPACE (an empty file),
# CODESCOUT_QDRANT_URL=http://127.0.0.1:1, CODESCOUT_ENV_FILE=<missing file>:
codescout doc find --limit 5 --json &   # x N
```

`docs/boxes/quality/probes/files/2026-11-26-how-long-does-one-codescout-doc-process-take-when-the-cli/probe-cli-derived-timing.py` runs the N=2 and N=5 cases (rows `concurrent cold`) and prints how many processes failed.

## Environment
Linux 7.2 zen, 64 cores, `/dev/shm` tmpfs, rustc 1.99.1, codescout 0.15.0. Load average about 7 at the start. A shared or a separate catalog (`LIBRARIAN_DB`) per process makes no difference to the result.

## Root cause
Mechanism: every cold process runs the whole build (history walk, parse, `prepare`) outside any lock, then opens a deferred write transaction and runs `DELETE FROM checkout` as its first write (`src/librarian/derived/build.rs:465-467`, in `rebuild_from`). That statement takes the write lock; SQLite waits up to `BUSY_TIMEOUT_MS` = 5000 ms for it (`src/librarian/derived/schema.rs:22`, set at `schema.rs:308`). The write transaction of a full build holds the lock for about 1.2 s in a release build here (the gaps between the `derived index refreshed` lines in Evidence are 1.17 to 1.34 s), and the other processes wait for it. They do not wait in a queue: SQLite's busy handler sleeps and polls (the bundled `sqliteDefaultBusyCallback` sleeps 1, 2, 5, 10, 15, 20, 25, 25, 25, 50, 50 and then 100 ms between tries, `sqlite3.c` in `libsqlite3-sys`), so which waiting process takes the lock when it is released is not decided by who arrived first, and a process can be passed over again and again until its 5000 ms are used. With N processes the total time to write is about N x 1.2 s, so a process that is passed over until its 5 s end fails; from N=5 that is a matter of chance (3 of 15 runs in release), at N=8 it was 3 of 8 in each of 2 runs, and in a dev build (cold build of 19 to 24 s, hold not measured) 2 of 5 in 3 of 3 runs. The refresh path of a warm index did not fail in the same way (see Evidence). The first draft of this record modelled a first-come queue ("the k-th process waits about (k-1) x 1.2 s"); the run-to-run spread at N=5 (a failure in 3 runs of 15, not in every run) does not fit that, and the polling does.

The statement was identified by measurement, not by reading: a throwaway copy of the code with `.context("STMT ...")` on each statement of `rebuild_from` reported `STMT delete checkout: database is locked: Error code 5` on every failure (8 processes, 2 runs, 6 failures). The unmodified binary's failure text has no statement name, because those statements carry no `.context`.

measured 2026-11-19: see Evidence. Not yet checked: a remedy (a build lock around the whole cold build, a longer or retried busy timeout, or an early write that claims the lock before the build). That is an operator ruling and is not part of this record.

## Evidence
Release build of `208c90850`, `/dev/shm`, separate catalog per process (a shared catalog gave the same result), every run starting with no `derived.db`. Wall times are each process's own, from spawn to exit.

| processes started together | runs | runs with a failed process | failed processes | wall of the last (median) |
|---|---|---|---|---|
| 2 | 15 (8 + 2 in the repro script, 5 in the probe) | 0 | 0 | 6.8 s |
| 3 | 10 | 0 | 0 | 8.2 s |
| 5 | 15 | 3 | 3 of 75 | 9.5 to 11.1 s |
| 8 (copy of the binary with statement names) | 2 | 2 | 3 and 3 of 8 | 11.8 and 11.9 s (first script) |

Failing processes of the N=5 runs ended 9.6 to 9.8 s after the start. A single cold process takes 5.5 s.

Dev build (opt-level 0), N=3: 0 of 3 runs failed (wall 19 to 23 s). N=5: 3 of 3 runs, 2 of 5 processes each (wall 20 to 24 s).

Warm index after one uncommitted edit (the refresh runs concurrently): N=2, 6 runs: 0 failed (wall 0.15 to 0.17 s); N=5, 6 runs: 0 failed (wall 0.16 to 0.26 s).

The order of the writes, from the `derived index refreshed` log lines of one N=5 release run (separate catalogs): the four successful processes logged at 18.298, 19.465, 20.809 and 22.089 (seconds of the minute), gaps of 1.17, 1.34 and 1.28 s; the failing process, started at 12.40, logged its error at 21.99, before the fourth writer finished.

The first sighting was in this task's own test run: three `cli_doc` tests that did not set a cwd ran the dev-build CLI in the checkout itself, on a loaded machine with a 182 MB index. Two of them failed with the text above after about 25 s (the third's failure was not read). That was attributed to `derived.db` before it was measured; the measurements above support it.

## Hypotheses tried
1. **Hypothesis:** the shared old catalog (`LIBRARIAN_DB`) is what locks. **Test:** the same runs with one catalog per process. **Verdict:** rejected; failures occurred with both, none attributable to the catalog (the failing text carries no catalog path and the failing statement is `DELETE FROM checkout` of the derived index).
2. **Hypothesis:** the busy timeout is waited on a read, not the write. **Test:** statement names added to a copy of the code. **Verdict:** rejected; the first write statement fails.
3. **Hypothesis:** a warm refresh fails too. **Test:** N=2 and N=5 after one edit, 12 runs. **Verdict:** rejected in this data (the refresh holds the lock only for its deletes and inserts and is short). Not shown for a refresh after a rebase or checkout.

## Fix
Landed (build lock, chosen by the operator 2026-12-04): `open_fresh_body` (`src/librarian/derived/reader.rs`) takes an `flock` on `.codescout/derived.db.build-lock` (`src/librarian/derived/build_lock.rs`) when the index is not current, looks again, and builds only if it is still not current; the others wait up to 60 s and find it built. A process that cannot lock builds as before. The kernel frees the lock when its holder dies. The lock name is under the `derived.db*` ignore glob, and a link at it is refused by the guard. Test `concurrent_cold_opens_build_the_index_once` (six threads): without the lock all six report `Updated`; with it exactly one does. Not measured: the probe `probe-cli-derived-timing.py` rows `concurrent cold` against a release build at N=5 and N=8, which is the check that the failure is gone in the case the entry measured. Run it to verify.

History: not started; a remedy changes the lock design, the busy timeout or the build, which is an operator ruling.

## Tests added
None. A test would need N processes and a cold index of a repository big enough that the writes of N processes together outlast the 5 s timeout of one that is passed over; the probe script is the instrument.

## Workarounds
Run the CLI once on a fresh checkout before running many at once (`codescout doc find --limit 1`), or retry a call that exits 1 with `database is locked`. A test harness should run each CLI process in its own temporary directory, not in the checkout (`tests/cli_doc.rs::run_cmd` does since E4c-1 Task 4).

## Resume
Rule on a remedy (build lock around the cold build, retry, or a claim on the write lock before the build). Then add a test that holds the write lock longer than the timeout and expects the waiting process to retry or to say "another process is building the index" in place of `database is locked`. Anchor: `docs/boxes/quality/probes/files/2026-11-26-how-long-does-one-codescout-doc-process-take-when-the-cli/probe-cli-derived-timing.py` rows `concurrent cold`.

## References
- `src/librarian/derived/build.rs:465-467` (the first write of a full build), `src/librarian/derived/schema.rs:22` and `:308` (the busy timeout), `src/librarian/derived/reader.rs:93` (`open_fresh_body`, which refreshes), `src/librarian/tools/get_derived.rs:179-187` (where the error is turned into the message above).
- `docs/boxes/quality/probes/files/2026-11-26-how-long-does-one-codescout-doc-process-take-when-the-cli/probe-cli-derived-timing.py`, `docs/PROBES.md` (the instrument row).
- E4c-1 Task 4 report, `.superpowers/sdd/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli/task-4-report.md` (concern 3).

## Fix provenance

- **SHA:** `c6a1fee382e2c9e0eb1fa7a082bb4491916f5b66` (`experiments`)
- **patch-id:** `3871fd9bac4b30c911903904af059226a69fc8aa`

## Closed

Verified 2026-12-11 on the release binary built that day. The `concurrent cold` rows of `probe-cli-derived-timing.py`, driven at N=5 and N=8 with 10 runs each on a `/dev/shm` clone: 0 of 50 and 0 of 80 processes failed (the report had 3 of 75 at N=5 and 3 of 8 at N=8). Wall time of the last process: median 9.8 s and 10.0 s. Regression test `concurrent_cold_opens_build_the_index_once` passes at `285903ea5`. Not measured: a dev build.
