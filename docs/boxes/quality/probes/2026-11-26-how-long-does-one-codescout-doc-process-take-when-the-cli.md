---
kind: entry
status: live
title: How long does one codescout doc process take when the CLI reads the derived index, against the old catalog?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- performance
---

**Measures:** **How long one `codescout doc` or `codescout call doc` process takes, from spawn to exit, when the CLI reads the derived index and when it reads the old catalog.** Fresh process per run, timed with `time.perf_counter()` around `subprocess.run`, on two clones of a repository: one that has opted in (the `.gitignore` line `/.codescout/derived.db*` at `HEAD`) and one that has not. Rows: `doc get <key>` and `doc find --limit 5` on a current index, after one uncommitted edit, and cold (no `derived.db`); the same two on the old catalog (five rows); and one box verb sequence, three `codescout call doc` processes (create, then find, then update); and 2 and 5 `doc find` processes started together on a cold checkout, with a count of the ones that failed

**Run:** `codescout py <attached probe-cli-derived-timing.py> --binary <release codescout> --key <a document key> [--source REPO] [--workdir /dev/shm/cli-derived-timing] [-n 7] [--cold-n 5] [--keep] [--json]`; `--help` states the blind spots

**Know before you run it:** **Measured 2026-11-19 on `52fa68b35` (E4c-1 Task 4), a release build, 64 cores, a `/dev/shm` clone of this repository (about 10,500 commits, 6,800 tracked files), `--key probes`, n=7 and cold n=5; seconds, min / median.** Derived, `get`: current 0.065 / 0.068, after one edit 0.129 / 0.133, cold 5.48 / 5.50. Derived, `find --limit 5`: 0.076 / 0.078, 0.140 / 0.144, cold 5.47 / 5.64. Old catalog: `get` 0.027 / 0.027, `find` 0.059 / 0.060, and no change after an edit (an old read does not look at the file). Box sequence: derived create 0.034 / 0.036, find after the create 0.163 / 0.181, update 0.033 / 0.035, total 0.234 / 0.251; old catalog total 0.129 / 0.132. **Concurrent cold `doc find` (new rows):** 2 processes started together on a checkout with no `derived.db`, wall of the last 6.79 / 6.85 s; 5 processes 10.89 / 10.97 s (n=5, no failure in that run). **Each process builds the whole index itself and then waits for the write lock; the waiting processes do not form a queue (SQLite's busy handler sleeps and polls, so arrival order does not decide who writes next), and one that waits past the 5 s busy timeout exits 1 with `database is locked`.** Across 15 runs of 5 processes in release, 3 runs had one failed process; in 2 runs of 8 processes, 3 failed each; in 3 runs of 5 in a dev build, 2 failed each; with 2 or 3 processes none failed in 28 runs. A warm index after one edit with 2 or 5 processes: none failed in 12 runs. Bug: `docs/issues/2026-11-19-concurrent-cold-doc-reads-on-one-checkout-fail-with-database-is-locked.md`. **Floors, not forecasts: warm page cache (the clones were just written), no other load (the timed rows run one process at a time; only the concurrent rows run several, and only their own 2 or 5), this repository's shape, one edit of one small file, five old-catalog rows, Qdrant pointed at a closed port and no embedder.** A hook that runs the CLI in a checkout with no `derived.db` pays the cold figure once per checkout; a later run pays the refresh only when a file changed. **The E4a state doc measured 18.3 s cold and 1.8 s after an edit in-process on a build of that day; this probe does not reproduce either at the tip (5.5 s, 0.13 s). Why was not investigated:** the repository, the code and the harness all differ. A `doc get` after the edit reports `refresh=Updated { history: Reused, work: Incremental { reread: N } }` on stderr, so the refresh is real and not skipped. The script edits the clones, never the source, and removes both clones when it ends unless `--keep` is given (each holds a 180 MB index on a tmpfs, so in RAM)
