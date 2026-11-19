# Task 4 wave 2: where the door's usage-row cost goes, and what limit is sound

Date: 2026-11-19. Feature branch `feat/door-usage-20261118` at `f4f4befab`, not touched (no edit, no commit). A throwaway worktree `door-proto-20261119` was used for the prototype and has been removed (see "Cleanup").
Everything below was measured on ONE host (64 cores, btrfs on NVMe, shared with other Claude sessions; load average 24 to 150 during the wave, recorded per series). Nothing was run against `/home/marius/work/claude/codescout/.codescout/usage.db`: it was read once with `sqlite3 .backup` (2.1 s, 441 999 360 bytes) and its `usage-lock-holds.log` and `usage-dropped-rows.log` were read as text.

## Verdict in six lines

1. The cost of the row is **fsync, not the heavy open**. On `/dev/shm` the new door is level with the old one (35.5 vs 35.2 ms with no other connection, 35.8 vs 35.1 ms with a server-like one). `open_db` plus its migration probes, index checks, backfill gate and the retention sweep add about 0.6 ms in total (replay below). A "light open" (open, busy timeout, INSERT; no pragma, no CREATE, no probes, no sweep of the open) does **not** remove the cost: it has the same five fsyncs.
2. With no other connection on `usage.db` the door is the last connection, so each call creates the WAL (header fsync + directory fsync), commits (fsync), then checkpoints on close (WAL fsync + db fsync): 5 fsyncs, +25 to +49 ms here, 1.6 to 2.1 times the old door. With a server holding the file the WAL already exists and the door pays one commit fsync: +8 to +22 ms, 1.1 to 1.6 times.
3. The old door's time grows with a slow CPU (about x7 to x10 at 1/8 of a core) and the row cost does not, so the ratio shrinks on a slow CPU (1.13 to 1.25 at 1/8 core). On a busy or slow disk the ratio grows (up to 3.1 times with a `dd` writer on the same file system).
4. Lock waits are a separate cost that no change of the open or of the sync mode removes: a writer that holds the write lock for 1 s delays every door call by about 1 s (heavy 811 to 1082 ms median); at 5 s the door waits up to its whole 5 s busy timeout (median 3.0 to 5.0 s) and drops the row in 2 to 4 of 10 calls. The live database has this profile already (see "Real busy database").
5. A lean write (open, 250 ms busy timeout, INSERT only, `synchronous=OFF`, no checkpoint on close) measured 0.97 to 1.06 times the old door in the 8 series without a lock holder that include an old arm (idle with and without a server connection, 441 MB db, 1/2 and 1/8 core, `dd` disk load) and bounded the lock wait to about 250 ms; it also loses rows (2 to 15 of 20) when an adversarial writer holds the lock. It has a durability and corruption caveat (reasoned, not measured) for `OFF`.
6. Proposed limit (details in "What limit is sound"): added median at most the larger of +10 ms and +25% of the old door's median on the same machine, with and without a server connection; added latency at most 250 ms of lock wait plus 100 ms under a lock holder; stdout and exit code identical in every call.

## What runs on every open (read, not measured)

`src/usage/door.rs` `record_call` returns `Ok(false)` unless `<db root>/.codescout/usage.db` is a file, then calls `db::open_db(db_root)` and `db::write_record(...)`.
- `open_db` (`src/usage/db.rs` 5-367): `create_dir` of `.codescout` (EEXIST accepted), `Connection::open`, `busy_timeout(5 s)`, one `execute_batch` with `PRAGMA journal_mode = WAL` and two `CREATE TABLE IF NOT EXISTS`, then 16 `SELECT <col> FROM tool_calls LIMIT 0` probes (ALTER TABLE only when a column is missing), `CREATE INDEX IF NOT EXISTS` for four indexes (`tool_use_id`, `unrooted`, `unclassified`, `called_at`; each is a full-table scan the first time it has to be built), then `backfill_legacy_rows` (reads `PRAGMA user_version`; when it differs from `err_family_fingerprint()` it runs `UPDATE ... WHERE project_root IS NULL`, then a SELECT of unclassified error rows and one autocommit UPDATE per row, then stamps `user_version`).
- `write_record` (`db.rs` 557-666): one 31-column INSERT, `note_lock_hold` (log file only when the statement took 250 ms or more), a `sqlite_master` probe for `pika_observations`, then the retention sweep `DELETE FROM tool_calls WHERE called_at < datetime('now','-30 days')` (a write statement; one index seek when nothing is old) and `note_lock_hold` again. Every `?` there makes a failed sweep fail the whole call (inferred from the code: a sweep that hits the busy timeout after a successful INSERT would be logged by the door as "the usage record of this call was not written" although the row exists; not observed).

## 1. Decomposition (measured, two methods)

### 1a. strace of the real binary (`strace -f -ttt -T`, 3 runs per arm, scratch db, no other load of mine)

Span = first `statx` of `usage.db` (the `is_file` check in `record_call`) to the first `write(1, ...)` (the answer is printed after the record). The old door needs 17.4 to 17.8 ms from its `write(1)` to exit (3 runs); that tail is the same in every arm and is not part of the extra.

| arm, state | record_call span (3 runs) | fsyncs and their time (3 runs) |
|---|---|---|
| heavy (tip), no other connection | 50.9 / 67.8 / 39.8 ms | 5 fsyncs: 41.6 / 59.2 / 30.8 ms |
| light (open_db_light + write_record), no other connection | 49.2 / 66.4 / 61.1 ms | 5 fsyncs: 42.2 / 58.6 / 52.9 ms |
| lightfast (NORMAL, no ckpt, no sweep), no other connection | 28.6 / 54.6 / 46.9 ms | 2 fsyncs: 22.5 / 48.3 / 40.9 ms |
| heavy, server-like connection with WAL written | 12.1 / 18.1 / 13.7 ms | 2 fsyncs: 7.2 / 12.5 / 7.8 ms (one of them is the catalog db, 0.01 ms) |
| light, server-like connection | 15.7 / 18.0 / 16.4 ms | 2 fsyncs: 10.7 / 12.8 / 11.8 ms |
| lightfast, server-like connection | 4.2 / 5.4 / 4.2 ms | 0 fsyncs |

The five fsyncs of the no-connection case, in order (from the syscall sequence, e.g. `heavy-1`: fd 13 = `usage.db-wal` 8.1 ms, fd 15 = the directory 7.5 ms, fd 13 commit 8.0 ms, fd 13 WAL sync at checkpoint 7.0 ms, fd 12 = `usage.db` 11.0 ms): WAL header sync, directory sync (new WAL file), commit sync, WAL sync at close, db sync at close. Quiet fsyncs cost 7 to 15 ms here; one earlier strace run of the new door on a busy disk spent 1850.8 ms in the first fsync and 2661 ms in total in `record_call` (a single run, an outlier of the host, kept as evidence that fsync stalls of seconds exist on this btrfs).
Non-fsync time inside the span: 9.3 / 8.6 / 9.0 ms (heavy) vs 7.0 / 7.8 / 8.2 ms (light) under strace; the heavy open's extra work is within strace noise.

### 1b. Replay of the same statements in order (python sqlite3 on a copy of the scratch db, 30 iterations, medians; `door-cost/replay.py`)

| step | no other connection | server-like connection |
|---|---|---|
| open | 0.04 ms | 0.13 ms |
| `PRAGMA journal_mode = WAL` | 0.31 ms | 0.15 ms |
| two `CREATE TABLE IF NOT EXISTS` | 0.02 ms | 0.02 ms |
| 16 column probes | 0.12 ms | 0.11 ms |
| four `CREATE INDEX IF NOT EXISTS` | 0.02 ms | 0.02 ms |
| `PRAGMA user_version` (backfill gate) | 0.01 ms | 0.01 ms |
| **INSERT (autocommit: WAL create, header + dir sync, commit sync)** | **48.2 ms** (p90 78.6, max 92.4) | **14.8 ms** (p90 15.3) |
| pika probe + retention sweep (0 rows) | 0.11 ms | 0.11 ms |
| **close (checkpoint: WAL sync, db sync, WAL delete)** | **21.4 ms** (p90 38.9, max 72.6) | 0.04 ms |
| total open to close | 76.9 ms | 15.4 ms |

### Top 3 contributors (no other connection)

1. INSERT = WAL creation and first commit: **about 48 ms** (3 fsyncs). Measured (replay, and 5 fsyncs counted by strace on the real binary).
2. Checkpoint on close (the door is the last connection): **about 21 ms** (2 fsyncs plus page writes). Measured.
3. Everything the heavy open does (pragma, CREATE, 16 probes, 4 index checks, backfill gate, pika probe, sweep): **about 0.6 ms**. Measured in the replay; confirmed by `/dev/shm` (heavy minus old = +0.3 and +0.7 ms there).
With a server-like connection the whole cost is contributor 1 reduced to one commit fsync: about 15 ms (replay), +8 to +22 ms in whole-process runs.
Inferred, not measured: that the Rust binary's `rusqlite` behaves like python's `sqlite3` for these statements (same SQLite, same defaults; the strace fsync count of 5 and 2 matches the replay's expectation).

## Arms used below

| arm | what it is |
|---|---|
| `old` | `/home/marius/.cache/codescout/self-bin/df0e72e5e42bba4c8b2b339836bb844e/codescout` (pre-change; writes nothing) |
| `heavy` | NEW-heavy: branch tip `f4f4befab`, release build (RAM-pool slot 0), unmodified |
| `light` | prototype: `open_db_light` (open, 5 s busy timeout, nothing else) + the unchanged `write_record` (INSERT, pika probe, sweep) |
| `lightns` | `light` with `write_record` returning after the INSERT (no sweep) |
| `lightfast` | `lightns` + `PRAGMA synchronous=NORMAL` + `SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE` |
| `lightoff` | `lightns` + `PRAGMA synchronous=OFF` + `SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE` |
| `light250`, `lightfast250`, `lightoff250` | the same with `busy_timeout` 250 ms instead of 5 s |
| `protoheavy` | the prototype binary with `DOOR_PROTO_HEAVY=1` (the real `open_db`), to check the prototype build against the tip build |

The arm is chosen by environment variables read by the prototype binary only (`DOOR_PROTO_HEAVY`, `DOOR_PROTO_NOSWEEP`, `DOOR_PROTO_SYNC`, `DOOR_PROTO_NOCKPT`, `DOOR_PROTO_BUSY_MS`), so all arms of a series run against the same file at the same time, interleaved with a rotating order (iteration i starts at arm i mod k).
"No other connection" (N) series run `sqlite3.connect(db).close()` after every call (unmeasured) so a WAL left by an arm that does not checkpoint on close does not carry over to the next arm. "Server-like connection" (K) series keep a python connection open on the db that has committed one row, so the WAL exists and has its header written (what a running MCP server does).
Every series: 1 un-measured warm-up call per arm, then n calls per arm (20 unless stated), `time.perf_counter` around `subprocess.run` of the door with stdout and stderr piped. Rows are counted afterwards from `session_id = 'door-<pid>'`; "stdout differs" counts calls whose stdout md5 differs from the first good call (answer bytes unchanged = 0).
Noise floor: the same code in two binaries (`heavy` vs `protoheavy`, series A0) differed by 93.3 vs 81.6 ms in the median (14%), so ratios closer than about 1.15 are not distinguishable on this host.

## Tables (one per condition)


#### Idle host, small scratch project (80 KB docs, db about 1 MB), NO server connection on usage.db (the door is the last connection: WAL created and deleted each call)

`A1c` label `A1c-nokeeper-rotated`; keeper=False; pre=``; hogs=-; load average at start [42.8, 60.4, 50.6], at end [41.8, 59.8, 50.5]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 41.5 | 46.7 | 50.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 66.8 | 96.0 | 223.4 | 1.61 | 20/20 | [0] | 0 |
| light | 20 | 79.0 | 97.7 | 152.8 | 1.90 | 20/20 | [0] | 0 |
| lightns | 20 | 78.7 | 113.7 | 161.2 | 1.90 | 20/20 | [0] | 0 |
| lightfast | 20 | 58.9 | 69.0 | 90.8 | 1.42 | 20/20 | [0] | 0 |

`A3` label `A3-small-nokeeper-rerun`; keeper=False; pre=``; hogs=-; load average at start [49.0, 76.1, 66.7], at end [51.1, 75.6, 66.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 53.4 | 56.7 | 58.5 | 1.00 | - | [0] | 0 |
| heavy | 20 | 89.5 | 118.9 | 167.4 | 1.68 | 20/20 | [0] | 0 |
| light | 20 | 113.2 | 129.0 | 602.0 | 2.12 | 20/20 | [0] | 0 |
| lightns | 20 | 107.4 | 125.2 | 135.6 | 2.01 | 20/20 | [0] | 0 |
| lightfast | 20 | 80.3 | 89.5 | 93.4 | 1.50 | 20/20 | [0] | 0 |

`A4` label `A4-small-nokeeper`; keeper=False; pre=``; hogs=-; load average at start [24.5, 39.5, 52.5], at end [24.1, 39.1, 52.3]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 43.6 | 46.5 | 48.7 | 1.00 | - | [0] | 0 |
| heavy | 20 | 79.6 | 91.2 | 95.1 | 1.83 | 20/20 | [0] | 0 |
| lightfast | 20 | 71.2 | 79.5 | 95.0 | 1.63 | 20/20 | [0] | 0 |
| lightoff | 20 | 45.6 | 47.7 | 48.2 | 1.05 | 20/20 | [0] | 0 |


#### Idle host, small scratch project, a server-like connection holds usage.db open and has written one row (WAL exists)

`A2` label `A2-small-keeper-write`; keeper=True; pre=``; hogs=-; load average at start [54.8, 78.1, 67.2], at end [49.0, 76.1, 66.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 44.8 | 54.2 | 56.5 | 1.00 | - | [0] | 0 |
| heavy | 20 | 59.0 | 180.5 | 733.8 | 1.32 | 20/20 | [0] | 0 |
| light | 20 | 57.6 | 106.9 | 516.4 | 1.29 | 20/20 | [0] | 0 |
| lightns | 20 | 61.0 | 139.8 | 571.8 | 1.36 | 20/20 | [0] | 0 |
| lightfast | 20 | 43.5 | 50.0 | 56.4 | 0.97 | 20/20 | [0] | 0 |

`A5` label `A5-small-keeper`; keeper=True; pre=``; hogs=-; load average at start [24.1, 39.1, 52.3], at end [23.6, 38.8, 52.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 36.3 | 50.8 | 407.4 | 1.00 | - | [0] | 0 |
| heavy | 20 | 58.1 | 67.2 | 93.4 | 1.60 | 20/20 | [0] | 0 |
| lightfast | 20 | 41.5 | 47.1 | 53.6 | 1.14 | 20/20 | [0] | 0 |
| lightoff | 20 | 38.0 | 45.0 | 121.1 | 1.05 | 20/20 | [0] | 0 |


#### Check that the prototype binary in heavy mode equals the branch build (same arms, different binaries)

`A0` label `A0-heavy-vs-protoheavy`; keeper=False; pre=``; hogs=-; load average at start [45.7, 61.2, 50.8], at end [42.8, 60.4, 50.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| heavy | 20 | 93.3 | 130.5 | 136.9 | - | 20/20 | [0] | 0 |
| protoheavy | 20 | 81.6 | 102.6 | 666.6 | - | 20/20 | [0] | 0 |


#### Real-size database (441 MB copy, 161 236 rows), no server connection

`B1` label `B1-real441MB-nokeeper`; keeper=False; pre=``; hogs=-; load average at start [38.8, 50.6, 48.5], at end [124.5, 77.1, 58.3]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 68.6 | 187.2 | 14790.8 | 1.00 | - | [0] | 0 |
| heavy | 20 | 150.6 | 3270.8 | 13007.9 | 2.20 | 20/20 | [0] | 0 |
| light | 20 | 146.0 | 1713.0 | 2223.5 | 2.13 | 20/20 | [0] | 0 |
| lightns | 20 | 129.5 | 1564.9 | 14142.6 | 1.89 | 20/20 | [0] | 0 |
| lightfast | 20 | 91.3 | 946.0 | 13663.3 | 1.33 | 20/20 | [0] | 0 |

`B1b` label `B1b-real441MB-nokeeper`; keeper=False; pre=``; hogs=-; load average at start [114.8, 77.3, 58.6], at end [149.8, 92.1, 64.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 84.5 | 109.5 | 704.0 | 1.00 | - | [0] | 0 |
| heavy | 20 | 138.8 | 908.7 | 6767.1 | 1.64 | 20/20 | [0] | 0 |
| light | 20 | 157.1 | 608.9 | 3278.8 | 1.86 | 20/20 | [0] | 0 |
| lightns | 20 | 150.6 | 1633.6 | 1795.5 | 1.78 | 20/20 | [0] | 0 |
| lightfast | 20 | 98.3 | 598.6 | 10611.7 | 1.16 | 20/20 | [0] | 0 |

`B3` label `B3-real-nokeeper`; keeper=False; pre=``; hogs=-; load average at start [23.6, 38.8, 52.1], at end [28.1, 38.0, 51.3]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 48.2 | 103.5 | 259.0 | 1.00 | - | [0] | 0 |
| heavy | 20 | 97.3 | 2730.8 | 4014.8 | 2.02 | 20/20 | [0] | 0 |
| lightfast | 20 | 72.1 | 104.6 | 2121.7 | 1.50 | 20/20 | [0] | 0 |
| lightoff | 20 | 46.7 | 61.5 | 439.8 | 0.97 | 20/20 | [0] | 0 |


#### Real-size database, server-like connection holding the file

`B2` label `B2-real441MB-keeper-write`; keeper=True; pre=``; hogs=-; load average at start [152.4, 93.6, 65.3], at end [150.7, 95.2, 66.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 88.1 | 113.1 | 152.9 | 1.00 | - | [0] | 0 |
| heavy | 20 | 96.6 | 121.5 | 157.8 | 1.10 | 20/20 | [0] | 0 |
| light | 20 | 96.4 | 123.7 | 147.0 | 1.09 | 20/20 | [0] | 0 |
| lightns | 20 | 97.1 | 136.2 | 252.3 | 1.10 | 20/20 | [0] | 0 |
| lightfast | 20 | 84.3 | 105.6 | 119.2 | 0.96 | 20/20 | [0] | 0 |


#### CPU contention, door pinned to core 37 with N hogs on that core, server-like connection

`D-hogs0-K` label `D-cpu-hogs0-K`; keeper=True; pre=`taskset -c 37`; hogs=0; load average at start [64.0, 84.6, 65.4], at end [68.0, 84.8, 65.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 35.1 | 55.2 | 547.9 | 1.00 | - | [0] | 0 |
| heavy | 20 | 52.4 | 66.4 | 69.5 | 1.49 | 20/20 | [0] | 0 |
| light | 20 | 55.8 | 81.8 | 1844.8 | 1.59 | 20/20 | [0] | 0 |
| lightfast | 20 | 37.8 | 67.1 | 268.2 | 1.08 | 20/20 | [0] | 0 |

`D-hogs1-K` label `D-cpu-hogs1-K`; keeper=True; pre=`taskset -c 37`; hogs=1; load average at start [63.4, 83.6, 65.4], at end [75.9, 85.5, 66.2]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 57.5 | 68.0 | 119.6 | 1.00 | - | [0] | 0 |
| heavy | 20 | 69.1 | 105.7 | 2884.6 | 1.20 | 20/20 | [0] | 0 |
| light | 20 | 69.1 | 103.5 | 269.8 | 1.20 | 20/20 | [0] | 0 |
| lightfast | 20 | 60.6 | 71.7 | 94.1 | 1.05 | 20/20 | [0] | 0 |

`D-hogs3-K` label `D-cpu-hogs3-K`; keeper=True; pre=`taskset -c 37`; hogs=3; load average at start [64.5, 82.5, 65.6], at end [58.8, 80.3, 65.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 121.2 | 128.1 | 147.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 137.5 | 148.2 | 168.2 | 1.13 | 20/20 | [0] | 0 |
| light | 20 | 138.2 | 159.6 | 177.1 | 1.14 | 20/20 | [0] | 0 |
| lightfast | 20 | 123.6 | 132.4 | 161.2 | 1.02 | 20/20 | [0] | 0 |

`D-hogs7-K` label `D-cpu-hogs7-K`; keeper=True; pre=`taskset -c 37`; hogs=7; load average at start [67.4, 80.9, 65.6], at end [118.7, 91.9, 69.9]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 340.6 | 398.4 | 448.4 | 1.00 | - | [0] | 0 |
| heavy | 20 | 398.7 | 465.1 | 4572.5 | 1.17 | 20/20 | [0] | 0 |
| light | 20 | 396.6 | 454.9 | 579.2 | 1.16 | 20/20 | [0] | 0 |
| lightfast | 20 | 372.2 | 560.1 | 1167.5 | 1.09 | 20/20 | [0] | 0 |

`D2-hogs1-K` label `D2-cpu-hogs1-K`; keeper=True; pre=`taskset -c 37`; hogs=1; load average at start [28.7, 37.6, 51.0], at end [44.8, 40.8, 51.8]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 85.4 | 103.6 | 132.5 | 1.00 | - | [0] | 0 |
| heavy | 20 | 108.2 | 147.6 | 647.1 | 1.27 | 20/20 | [0] | 0 |
| lightoff | 20 | 90.3 | 112.8 | 119.8 | 1.06 | 20/20 | [0] | 0 |

`D2-hogs7-K` label `D2-cpu-hogs7-K`; keeper=True; pre=`taskset -c 37`; hogs=7; load average at start [42.5, 40.3, 51.6], at end [37.9, 39.5, 51.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 248.0 | 345.8 | 441.3 | 1.00 | - | [0] | 0 |
| heavy | 20 | 281.2 | 521.3 | 1301.7 | 1.13 | 20/20 | [0] | 0 |
| lightoff | 20 | 245.1 | 355.3 | 471.4 | 0.99 | 20/20 | [0] | 0 |


#### CPU contention, door pinned to core 37 with N hogs on that core, no server connection

`D-hogs0-N` label `D-cpu-hogs0-N`; keeper=False; pre=`taskset -c 37`; hogs=0; load average at start [68.0, 84.8, 65.7], at end [63.4, 83.6, 65.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 27.9 | 28.6 | 29.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 51.3 | 65.2 | 101.1 | 1.84 | 20/20 | [0] | 0 |
| light | 20 | 61.1 | 71.1 | 86.9 | 2.19 | 20/20 | [0] | 0 |
| lightfast | 20 | 44.9 | 46.2 | 61.7 | 1.61 | 20/20 | [0] | 0 |

`D-hogs1-N` label `D-cpu-hogs1-N`; keeper=False; pre=`taskset -c 37`; hogs=1; load average at start [75.9, 85.5, 66.2], at end [64.5, 82.5, 65.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 59.1 | 62.7 | 77.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 104.9 | 1188.3 | 4528.3 | 1.77 | 20/20 | [0] | 0 |
| light | 20 | 104.4 | 521.8 | 1344.1 | 1.77 | 20/20 | [0] | 0 |
| lightfast | 20 | 80.7 | 129.6 | 160.9 | 1.37 | 20/20 | [0] | 0 |

`D-hogs3-N` label `D-cpu-hogs3-N`; keeper=False; pre=`taskset -c 37`; hogs=3; load average at start [58.8, 80.3, 65.1], at end [67.4, 80.9, 65.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 170.7 | 195.5 | 234.5 | 1.00 | - | [0] | 0 |
| heavy | 20 | 205.3 | 291.9 | 1254.0 | 1.20 | 20/20 | [0] | 0 |
| light | 20 | 216.8 | 277.9 | 763.6 | 1.27 | 20/20 | [0] | 0 |
| lightfast | 20 | 198.1 | 221.7 | 268.2 | 1.16 | 20/20 | [0] | 0 |

`D-hogs7-N` label `D-cpu-hogs7-N`; keeper=False; pre=`taskset -c 37`; hogs=7; load average at start [118.7, 91.9, 69.9], at end [100.3, 90.4, 70.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 269.4 | 313.1 | 351.9 | 1.00 | - | [0] | 0 |
| heavy | 20 | 303.9 | 383.4 | 422.6 | 1.13 | 20/20 | [0] | 0 |
| light | 20 | 338.2 | 420.3 | 449.2 | 1.26 | 20/20 | [0] | 0 |
| lightfast | 20 | 293.3 | 355.5 | 747.2 | 1.09 | 20/20 | [0] | 0 |

`D2-hogs1-N` label `D2-cpu-hogs1-N`; keeper=False; pre=`taskset -c 37`; hogs=1; load average at start [44.8, 40.8, 51.8], at end [42.5, 40.3, 51.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 58.7 | 61.3 | 61.7 | 1.00 | - | [0] | 0 |
| heavy | 20 | 89.0 | 93.8 | 103.4 | 1.52 | 20/20 | [0] | 0 |
| lightoff | 20 | 60.2 | 61.3 | 75.6 | 1.03 | 20/20 | [0] | 0 |

`D2-hogs7-N` label `D2-cpu-hogs7-N`; keeper=False; pre=`taskset -c 37`; hogs=7; load average at start [37.9, 39.5, 51.1], at end [34.2, 38.5, 50.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 237.4 | 256.9 | 270.0 | 1.00 | - | [0] | 0 |
| heavy | 20 | 295.7 | 311.0 | 891.6 | 1.25 | 20/20 | [0] | 0 |
| lightoff | 20 | 243.5 | 257.2 | 259.8 | 1.03 | 20/20 | [0] | 0 |


#### Disk contention (same btrfs): dd oflag=dsync loop, and 4 processes doing 4 KB write+fsync in a loop

`E-dd-K` label `E-io-dd-dsync-K`; keeper=True; pre=``; hogs=-; load average at start [87.3, 88.0, 69.5], at end [81.0, 86.6, 69.2]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 35.5 | 37.2 | 38.6 | 1.00 | - | [0] | 0 |
| heavy | 20 | 58.9 | 103.4 | 236.4 | 1.66 | 20/20 | [0] | 0 |
| light | 20 | 55.4 | 60.3 | 68.7 | 1.56 | 20/20 | [0] | 0 |
| lightfast | 20 | 35.8 | 38.6 | 39.8 | 1.01 | 20/20 | [0] | 0 |

`E-fsl-K` label `E-io-4x-fsync-loop-K`; keeper=True; pre=``; hogs=-; load average at start [81.0, 86.6, 69.2], at end [72.1, 84.6, 68.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 35.6 | 37.3 | 37.5 | 1.00 | - | [0] | 0 |
| heavy | 20 | 64.8 | 87.5 | 150.6 | 1.82 | 20/20 | [0] | 0 |
| light | 20 | 63.8 | 82.3 | 114.2 | 1.79 | 20/20 | [0] | 0 |
| lightfast | 20 | 36.3 | 39.2 | 39.8 | 1.02 | 20/20 | [0] | 0 |

`E-dd-N` label `E-io-dd-dsync-N`; keeper=False; pre=``; hogs=-; load average at start [72.1, 84.6, 68.7], at end [64.6, 82.5, 68.2]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 36.5 | 39.8 | 42.3 | 1.00 | - | [0] | 0 |
| heavy | 20 | 104.3 | 174.3 | 207.9 | 2.86 | 20/20 | [0] | 0 |
| light | 20 | 151.6 | 245.6 | 376.5 | 4.15 | 20/20 | [0] | 0 |
| lightfast | 20 | 91.2 | 130.6 | 952.2 | 2.50 | 20/20 | [0] | 0 |

`E-fsl-N` label `E-io-4x-fsync-loop-N`; keeper=False; pre=``; hogs=-; load average at start [64.6, 82.5, 68.2], at end [61.0, 81.5, 67.9]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 36.0 | 41.4 | 43.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 85.6 | 106.6 | 263.9 | 2.38 | 20/20 | [0] | 0 |
| light | 20 | 116.7 | 160.4 | 328.3 | 3.24 | 20/20 | [0] | 0 |
| lightfast | 20 | 72.2 | 107.3 | 118.4 | 2.01 | 20/20 | [0] | 0 |

`E2-dd-N` label `E2-io-dd-N`; keeper=False; pre=``; hogs=-; load average at start [34.2, 38.5, 50.6], at end [32.4, 38.0, 50.3]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 38.1 | 47.1 | 50.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 119.2 | 188.9 | 287.3 | 3.13 | 20/20 | [0] | 0 |
| lightoff | 20 | 40.3 | 44.4 | 51.9 | 1.06 | 20/20 | [0] | 0 |


#### Scratch project on /dev/shm (no disk)

`F-shm-K` label `F-devshm-K`; keeper=True; pre=``; hogs=-; load average at start [59.5, 79.8, 67.7], at end [59.5, 79.8, 67.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 35.1 | 38.3 | 41.8 | 1.00 | - | [0] | 0 |
| heavy | 20 | 35.8 | 42.3 | 44.5 | 1.02 | 20/20 | [0] | 0 |
| light | 20 | 36.6 | 39.4 | 42.5 | 1.04 | 20/20 | [0] | 0 |
| lightfast | 20 | 35.2 | 36.9 | 47.2 | 1.00 | 20/20 | [0] | 0 |

`F-shm-N` label `F-devshm-N`; keeper=False; pre=``; hogs=-; load average at start [59.5, 79.8, 67.7], at end [56.9, 78.9, 67.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 35.2 | 37.9 | 40.0 | 1.00 | - | [0] | 0 |
| heavy | 20 | 35.5 | 39.9 | 64.2 | 1.01 | 20/20 | [0] | 0 |
| light | 20 | 35.6 | 40.0 | 44.8 | 1.01 | 20/20 | [0] | 0 |
| lightfast | 20 | 35.1 | 37.9 | 38.7 | 1.00 | 20/20 | [0] | 0 |


#### Busy database: another process inserts a row every 1 ms (autocommit)

`G1` label `G1-writer-insert-loop-1ms`; keeper=False; pre=``; hogs=-; load average at start [61.7, 75.6, 67.0], at end [65.8, 75.5, 67.2]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 53.0 | 62.6 | 68.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 133.8 | 1100.3 | 5070.3 | 2.52 | 19/20 | [0] | 0 |
| light | 20 | 271.4 | 796.6 | 1490.7 | 5.12 | 20/20 | [0] | 0 |
| lightfast | 20 | 71.8 | 285.7 | 1191.1 | 1.35 | 20/20 | [0] | 0 |

`G1b` label `G1b-writer-insert-busy250`; keeper=False; pre=``; hogs=-; load average at start [32.3, 46.5, 56.5], at end [45.4, 47.7, 56.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 51.0 | 100.7 | 427.0 | 1.00 | - | [0] | 0 |
| heavy | 20 | 597.3 | 5049.1 | 5055.1 | 11.71 | 17/20 | [0] | 0 |
| light250 | 20 | 293.0 | 345.0 | 1281.8 | 5.75 | 8/20 | [0] | 0 |
| lightfast250 | 20 | 293.5 | 354.6 | 1383.0 | 5.75 | 9/20 | [0] | 0 |

`G1c` label `G1c-insert-loop`; keeper=False; pre=``; hogs=-; load average at start [32.4, 38.0, 50.3], at end [40.8, 39.6, 50.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 44.5 | 72.0 | 92.7 | 1.00 | - | [0] | 0 |
| heavy | 20 | 97.1 | 1402.7 | 5064.5 | 2.18 | 19/20 | [0] | 0 |
| lightoff | 20 | 123.1 | 1979.6 | 4079.2 | 2.77 | 20/20 | [0] | 0 |
| lightoff250 | 20 | 94.6 | 310.1 | 337.0 | 2.13 | 12/20 | [0] | 0 |


#### Busy database: another process holds BEGIN IMMEDIATE for 0.2 s, then 0.1 s gap, repeated

`G2` label `G2-writer-hold-0.2s`; keeper=False; pre=``; hogs=-; load average at start [65.8, 75.5, 67.2], at end [65.7, 75.0, 67.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 53.6 | 59.0 | 62.1 | 1.00 | - | [0] | 0 |
| heavy | 20 | 242.4 | 290.3 | 331.0 | 4.52 | 20/20 | [0] | 0 |
| light | 20 | 243.2 | 303.6 | 401.6 | 4.54 | 20/20 | [0] | 0 |
| lightfast | 20 | 145.1 | 287.1 | 288.8 | 2.71 | 20/20 | [0] | 0 |

`G2c` label `G2c-hold0.2`; keeper=False; pre=``; hogs=-; load average at start [40.8, 39.6, 50.4], at end [45.9, 40.7, 50.6]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 66.7 | 76.0 | 102.8 | 1.00 | - | [0] | 0 |
| heavy | 20 | 202.0 | 416.1 | 1185.4 | 3.03 | 20/20 | [0] | 0 |
| lightoff | 20 | 260.4 | 311.3 | 497.9 | 3.90 | 20/20 | [0] | 0 |
| lightoff250 | 20 | 65.8 | 309.6 | 320.4 | 0.99 | 18/20 | [0] | 0 |


#### Busy database: write lock held 1 s at a time

`G3` label `G3-writer-hold-1s`; keeper=False; pre=``; hogs=-; load average at start [65.7, 75.0, 67.1], at end [38.5, 66.4, 64.7]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 41.6 | 50.1 | 63.2 | 1.00 | - | [0] | 0 |
| heavy | 20 | 1081.7 | 1097.7 | 1113.0 | 26.00 | 20/20 | [0] | 0 |
| light | 20 | 1080.5 | 1085.9 | 1089.3 | 25.97 | 20/20 | [0] | 0 |
| lightfast | 20 | 1071.5 | 1080.8 | 2689.7 | 25.76 | 20/20 | [0] | 0 |

`G3b` label `G3b-writer-hold-1s-busy250`; keeper=False; pre=``; hogs=-; load average at start [37.5, 52.9, 59.5], at end [35.0, 49.9, 58.1]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 45.0 | 63.0 | 192.7 | 1.00 | - | [0] | 0 |
| heavy | 20 | 1058.5 | 3094.3 | 6516.7 | 23.52 | 20/20 | [0] | 0 |
| light250 | 20 | 294.5 | 663.8 | 6046.9 | 6.54 | 5/20 | [0] | 0 |
| lightfast250 | 20 | 293.9 | 317.9 | 1354.9 | 6.53 | 4/20 | [0] | 0 |

`G3c` label `G3c-hold1`; keeper=False; pre=``; hogs=-; load average at start [45.9, 40.7, 50.6], at end [56.2, 44.6, 51.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 20 | 60.6 | 80.3 | 94.1 | 1.00 | - | [0] | 0 |
| heavy | 20 | 811.1 | 1330.7 | 2121.6 | 13.38 | 20/20 | [0] | 0 |
| lightoff | 20 | 1077.6 | 1182.1 | 4993.1 | 17.78 | 20/20 | [0] | 0 |
| lightoff250 | 20 | 300.8 | 340.3 | 905.3 | 4.96 | 5/20 | [0] | 0 |


#### Busy database: write lock held 5 s at a time (n = 10)

`G4` label `G4-writer-hold-5s`; keeper=False; pre=``; hogs=-; load average at start [32.9, 63.8, 63.9], at end [60.9, 60.4, 62.4]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 10 | 55.6 | 107.4 | 601.4 | 1.00 | - | [0] | 0 |
| heavy | 10 | 2992.8 | 5077.4 | 5129.1 | 53.83 | 8/10 | [0] | 0 |
| light | 10 | 2615.6 | 5105.4 | 6615.0 | 47.04 | 9/10 | [0] | 0 |
| lightfast | 10 | 5051.4 | 5140.8 | 16582.0 | 90.85 | 8/10 | [0] | 0 |

`G4b` label `G4b-writer-hold-5s-busy250`; keeper=False; pre=``; hogs=-; load average at start [35.0, 49.9, 58.1], at end [32.3, 46.5, 56.5]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 10 | 41.2 | 45.8 | 49.5 | 1.00 | - | [0] | 0 |
| heavy | 10 | 4794.9 | 5083.4 | 8978.9 | 116.38 | 8/10 | [0] | 0 |
| light250 | 10 | 293.2 | 294.7 | 345.0 | 7.12 | 1/10 | [0] | 0 |
| lightfast250 | 10 | 294.8 | 297.9 | 375.1 | 7.16 | 2/10 | [0] | 0 |

`G4c` label `G4c-hold5`; keeper=False; pre=``; hogs=-; load average at start [56.2, 44.6, 51.4], at end [70.0, 49.8, 52.5]

| arm | n | median ms | p90 ms | max ms | med / old | rows written | exit codes | stdout differs |
|---|---|---|---|---|---|---|---|---|
| old | 10 | 47.7 | 77.5 | 97.8 | 1.00 | - | [0] | 0 |
| heavy | 10 | 5045.6 | 5093.1 | 5099.3 | 105.78 | 6/10 | [0] | 0 |
| lightoff | 10 | 4880.4 | 5051.0 | 5105.4 | 102.31 | 10/10 | [0] | 0 |
| lightoff250 | 10 | 80.5 | 299.5 | 305.7 | 1.69 | 6/10 | [0] | 0 |


#### Concurrent doors (same project, new binaries only unless `old`), all started at once with a barrier, 3 rounds

Each cell: n calls; wall time per call (median / p90 / max); time for the whole round (median / max); rows written of expected; all exit codes were 0 and no stdout differed in any cell. "server" = a python connection holding the db with one committed row; "none" = no other connection. First run (load 34 to 39): old, heavy, light, lightfast. Second run (load 60 to 70, a different time): heavy and lightoff.

| doors | state | arm | n | wall med ms | p90 | max | round total med / max ms | rows written |
|---|---|---|---|---|---|---|---|---|
| 8 | none | old | 24 | 63.3 | 66.2 | 68.0 | 67.8 / 69.0 | - |
| 8 | none | heavy | 24 | 193.6 | 316.3 | 454.0 | 423.8 / 454.9 | 24/24 |
| 8 | none | light | 24 | 193.1 | 417.0 | 859.4 | 423.1 / 860.7 | 24/24 |
| 8 | none | lightfast | 24 | 65.4 | 93.7 | 115.1 | 68.0 / 116.1 | 24/24 |
| 8 | server | old | 24 | 60.7 | 63.2 | 66.7 | 66.9 / 68.3 | - |
| 8 | server | heavy | 24 | 116.7 | 177.5 | 214.3 | 201.8 / 215.5 | 24/24 |
| 8 | server | light | 24 | 145.5 | 254.9 | 313.4 | 304.6 / 314.9 | 24/24 |
| 8 | server | lightfast | 24 | 60.4 | 63.1 | 65.1 | 66.0 / 66.4 | 24/24 |
| 32 | none | old | 96 | 154.9 | 167.0 | 174.0 | 177.5 / 178.2 | - |
| 32 | none | heavy | 96 | 414.2 | 887.1 | 1414.0 | 1193.1 / 1418.2 | 96/96 |
| 32 | none | light | 96 | 461.2 | 1164.9 | 1588.4 | 1511.3 / 1601.3 | 96/96 |
| 32 | none | lightfast | 96 | 120.7 | 129.8 | 161.3 | 130.0 / 165.1 | 96/96 |
| 32 | server | old | 96 | 110.7 | 127.6 | 134.9 | 131.8 / 139.0 | - |
| 32 | server | heavy | 96 | 300.0 | 1060.9 | 1440.5 | 1442.4 / 1444.0 | 96/96 |
| 32 | server | light | 96 | 297.3 | 1128.9 | 1529.8 | 1339.6 / 1534.4 | 96/96 |
| 32 | server | lightfast | 96 | 77.5 | 84.0 | 90.1 | 87.9 / 93.7 | 96/96 |
| 8 | none | heavy (2nd run) | 24 | 144.4 | 248.3 | 310.6 | 290.8 / 311.8 | 24/24 |
| 8 | none | lightoff | 24 | 56.3 | 60.3 | 62.2 | 62.9 / 63.7 | 24/24 |
| 8 | server | heavy (2nd run) | 24 | 130.5 | 194.3 | 246.7 | 208.5 / 248.1 | 24/24 |
| 8 | server | lightoff | 24 | 50.9 | 53.5 | 54.9 | 55.4 / 56.0 | 24/24 |
| 32 | none | heavy (2nd run) | 96 | 460.6 | 1712.7 | 2038.2 | 2033.8 / 2041.8 | 96/96 |
| 32 | none | lightoff | 96 | 80.0 | 96.5 | 111.7 | 115.2 / 115.3 | 96/96 |
| 32 | server | heavy (2nd run) | 96 | 503.2 | 2403.2 | 4408.2 | 1908.0 / 4415.2 | 96/96 |
| 32 | server | lightoff | 96 | 89.0 | 144.3 | 185.4 | 125.5 / 189.4 | 96/96 |

No row was lost with 32 doors at once even with the 5 s busy timeout: the doors queue on the commit fsyncs (about 32 x 10 to 40 ms), so the last door of a round waits 1.4 to 4.4 s for the heavy write. `lightoff` and `lightfast` have no fsync to queue on. Old at 32 concurrent is itself slower than old alone (155 vs 41 to 53 ms for a single call: 32 processes on a shared host).

#### First call after a change of build fingerprint, and on an older file (441 MB copy, one fresh copy per call, 4 calls per cell, `door-cost/flip.py`)

The live db's `user_version` is 676504337 and so is the tip build's `err_family_fingerprint`, so the tip does NOT run the backfill on the real db today (the stamp was unchanged after every run on the unflipped copies). A flip needs a taxonomy change; it was simulated with `PRAGMA user_version = 1` on a fresh copy. "no indexes" additionally drops the four indexes `open_db` creates (what a file made by a build without them looks like).

| state of the copy | arm | 4 calls (ms) | median ms | `user_version` after |
|---|---|---|---|---|
| fingerprint differs | old | 84.1, 94.6, 96.7, 82.5 | 89.4 | 1 |
| fingerprint differs | heavy | 423.5, 444.2, 361.5, 360.0 | 392.5 (+303 over old) | 676504337 (stamped) |
| fingerprint differs | light | 208.1, 202.4, 223.5, 222.1 | 215.1 | 1 (not stamped) |
| no indexes, fingerprint differs | old | 91.3, 86.4, 111.6, 89.6 | 90.4 | 1 |
| no indexes, fingerprint differs | heavy | 2963.4, 2709.8, 2628.9, 2878.5 | 2794 (+2.7 s over old) | 676504337 |
| no indexes, fingerprint differs | light | 1632.4, 1698.8, 1622.8, 2034.0 | 1666 (the sweep scans without the called_at index) | 1 |

So the first call after a flip costs +0.3 s on 441 MB (backfill: the 285 unclassified error rows are classified and updated one autocommit UPDATE each), and +2.7 s when the indexes also have to be built. Both happen once per file and are paid by whoever opens first; today that is the server. The light door pays no backfill but still pays the sweep scan when `called_at` is not indexed (1.7 s).

#### Older schema and the light open (one call each, `door-cost/schema_old.py`)

Four of the newest columns (`client_name`, `command_timed_out`, `command_exit`, `output_bytes`) were dropped with `ALTER TABLE ... DROP COLUMN` on the scratch db (720 door rows at that point).
- `light` (no migration): exit code 0, stdout 4128 bytes with the same md5 as the other arms, **no row written**, stderr warns `the usage record of this call was not written: table tool_calls has no column named output_bytes: Error code 1: SQL logic error`. The answer is unchanged; the row is lost.
- `heavy` (migrates): row written (721), the four columns back.
- `light` after that: row written (722).
So a light open on a file the server has not yet migrated drops the row with a warning and does no harm to the answer. It cannot migrate; a file that is not a codescout usage db at all (a 0-byte file, as in the previous report) fails the same way ("no such table").

## Real busy database (read from the live logs, nothing run against it)

`/home/marius/work/claude/codescout/.codescout/usage-lock-holds.log` (threshold 250 ms; the `insert` figure is the time of the INSERT statement, so it includes the wait for the lock, not only the hold): 2764 lines from 2026-11-09 to 2026-11-19. `insert` lines: 1571, p50 833 ms, p90 3349 ms, p99 7658 ms, max 21 362 ms. Per day the number of inserts at or above 250 ms was 30, 11, 16, 107, 175, 185 (2026-11-14 to 11-19). `retention_sweep` lines: 1120, p50 2605 ms, max 20 004 ms (before the `called_at` index; 20 lines since 2026-11-17, p50 712 ms). `backfill`: 73 lines, p50 2429 ms, max 12 444 ms.
`usage-dropped-rows.log` (server writers that hit the 5 s busy timeout): 236 lines, 104 on 11-09 and 107 on 11-10, then 1, 2, 6 and 16 (11-19 until 10:23).
Meaning: on this host the live database is already a place where one INSERT regularly waits seconds (fsync stalls on a loaded btrfs, plus peers). A door that waits for the same lock inherits those waits and the 5 s drop. This is not measured for the door; it is the server's own log.

## 5. Prototype diff (throwaway worktree, never committed, now removed)

Base `f4f4befab`. The environment variables exist only to run all arms from one binary; the proposal itself is the `open_db_light` body and, for the lean write, the three settings.

```diff
diff --git a/src/usage/db.rs b/src/usage/db.rs
index 280778fc7..d64ddad78 100644
--- a/src/usage/db.rs
+++ b/src/usage/db.rs
@@ -2,6 +2,28 @@ use anyhow::Result;
 use rusqlite::{params, Connection};
 use std::path::Path;
 
+/// PROTOTYPE (throwaway): the door's minimal open. The server has already created and migrated
+/// the file; this opens it, sets the busy timeout and does nothing else.
+pub fn open_db_light(project_root: &Path) -> Result<Connection> {
+    let path = project_root.join(".codescout").join("usage.db");
+    let conn = Connection::open(&path)?;
+    let busy_ms: u64 = std::env::var("DOOR_PROTO_BUSY_MS")
+        .ok()
+        .and_then(|v| v.parse().ok())
+        .unwrap_or(5000);
+    conn.busy_timeout(std::time::Duration::from_millis(busy_ms))?;
+    if let Some(v) = std::env::var_os("DOOR_PROTO_SYNC") {
+        conn.pragma_update(None, "synchronous", v.to_string_lossy().as_ref())?;
+    }
+    if std::env::var_os("DOOR_PROTO_NOCKPT").is_some() {
+        conn.set_db_config(
+            rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
+            true,
+        )?;
+    }
+    Ok(conn)
+}
+
 pub fn open_db(project_root: &Path) -> Result<Connection> {
     let path = project_root.join(".codescout").join("usage.db");
     // Create `.codescout/` ONLY, never the root above it: `create_dir_all` over a root that was
@@ -641,6 +663,9 @@ pub fn write_record<'a, B: Into<BuildProvenance<'a>>>(
     // project that has never seen the plugin run, rather than reference a table
     // that isn't there.
     // docs/issues/archive/2026-08-20-pika-observations-orphaned-by-the-retention-sweep.md
+    if std::env::var_os("DOOR_PROTO_NOSWEEP").is_some() {
+        return Ok(());
+    }
     let has_pika_observations = conn
         .query_row(
             "SELECT 1 FROM sqlite_master WHERE type='table' AND name='pika_observations'",
diff --git a/src/usage/door.rs b/src/usage/door.rs
index 6559ff3ae..59bc5b8dd 100644
--- a/src/usage/door.rs
+++ b/src/usage/door.rs
@@ -81,7 +81,11 @@ pub fn record_call(
     if !db_root.join(".codescout").join("usage.db").is_file() {
         return Ok(false);
     }
-    let conn = db::open_db(db_root)?;
+    let conn = if std::env::var_os("DOOR_PROTO_HEAVY").is_some() {
+        db::open_db(db_root)?
+    } else {
+        db::open_db_light(db_root)?
+    };
 
     let (outcome, error_msg) = match result {
         Ok(_) => ("success", None),
```

What a column mismatch does with the light open: see "Older schema" above (INSERT fails, the door warns on stderr, exit code and stdout unchanged, row dropped).
What the lean settings change in behaviour (reasoned from the SQLite documentation, not measured here): `synchronous=NORMAL` or `OFF` in WAL mode means a commit is not flushed to disk at commit time: a process kill loses nothing (the data is in the OS cache), an OS crash or power loss can lose the last door rows; with `NORMAL` the database stays consistent, with `OFF` the SQLite documentation does not promise that after an OS crash. `NO_CKPT_ON_CLOSE` leaves `usage.db-wal` and `usage.db-shm` on disk after the last connection closes; the next opener replays the WAL; a reader that copies only `usage.db` (for example `cp`) misses the door rows still in the WAL.

## What limit is sound (6)

The plan's 15 ms was a guess on an idle fast host. Measured, the same row costs +8 to +22 ms with a server holding the file, +25 to +49 ms without one, +68 to +81 ms with a `dd` writer on the disk and no server connection, and a lock holder adds as much as it holds. A fixed number of milliseconds is wrong in both directions: too tight on a disk or at no server, meaningless at 1/8 core where the old door itself takes 250 to 340 ms. The cost that scales with the machine is the old door's own time (CPU), so the limit is a ratio to it; the cost that does not scale (lock waits) needs an absolute bound.

Proposed limit, to be checked on the machine it runs on, with at least 20 interleaved calls per arm, once with a server-like connection and once without:
1. Ratio: median of the door with the row at most `max(old median + 10 ms, 1.25 x old median)`, where "old" is the same binary with no `usage.db` (or the pre-change binary) on the same project at the same time. 1.25 is above the 14% noise of identical code found on this host and below every heavy result without a server (1.6 to 2.2) and with a slow disk (1.66 to 3.1). The +10 ms floor keeps the test meaningful where the old door is 30 ms and 25% is 7 ms, which is less than one fsync.
2. Bound: the busy timeout of the door is at most 250 ms, so the worst added latency under a lock holder is the timeout plus the same measurement's noise: at most `250 ms + 100 ms` in a series with a lock held for 1 s and for 5 s, and the call still returns the same stdout and exit code. With 5 s the door adds up to 5.1 s (measured max 5129 ms) to a call that answers in 45 ms. A dropped row is reported by the door's existing stderr warning. Rows lost under an adversarial writer are not bounded by this limit (measured 2 to 15 of 20 lost with `lightoff250`).
3. Answer: stdout identical and exit code identical in every call (met by every arm in every series: 0 differences, all exit codes 0).
n = 20 per arm cannot show a p99; the bound above is checked on the max of the series, and 1 outlier in 20 from a host stall (old arms show 400 to 600 ms stalls) is read as noise only if the old arm shows one too.

### Verdicts per candidate and condition (median / old median from the tables; "ok" = within the ratio limit, "bound" = within the 250 ms + 100 ms bound)

| condition | heavy open (now) | light open (open + INSERT + sweep, sync FULL) | lean write (light, no sweep, `synchronous=OFF`, no ckpt on close, 250 ms busy) | detached writer (reasoning) |
|---|---|---|---|---|
| idle fast host, server holds the db | 1.32 to 1.60: FAIL ratio (+14 to +22 ms) | 1.29 (A2): FAIL | 1.05 (A5, `lightoff`): ok | caller +0.3 ms: ok |
| idle fast host, no other connection | 1.6 to 1.8: FAIL (+25 to +36 ms) | 1.9 to 2.1: FAIL | 1.05 (A4): ok | caller +0.3 ms: ok |
| 1/8 of a core (7 hogs on the core; old x7 to x10) | 1.13 to 1.25: ok, borderline (+33 to +58 ms) | 1.16 to 1.26: borderline | 0.99 to 1.03: ok | caller 0.3 to 4.5 ms (fork under load): ok; the child takes 32 ms for a `--version` exec at 1/8 core |
| slow or busy disk (`dd` dsync, 4 fsync loops) | 1.66 to 3.1: FAIL | 1.5 to 4.2: FAIL | 1.06 (`dd`, no server): ok | ok (off the critical path) |
| real-size 441 MB db | server holds it: 1.10 (+8.5 ms): ok; none: 1.6 to 2.2: FAIL | server: 1.09: ok; none: 1.9 to 2.1: FAIL | `lightoff` none: 0.97 (B3): ok; server held: only `lightfast` measured (0.96) | ok |
| busy db (lock holder 1 s / 5 s / 1 ms insert loop) | adds 1 s / up to 5.1 s; drops 2 to 4 of 10 at 5 s: FAIL bound | same | adds 250 ms (max 306 to 905 ms): bound ok in 3 of 4 series (one 905 ms); rows lost 2 to 15 of 20: row loss remains | caller unaffected: ok; the child has the same waits and lost rows, silently |
| 32 doors at once | wall med 300 to 503 ms vs old 111 to 155, max 1.4 to 4.4 s: FAIL; 0 rows lost | same (max 1.5 s) | wall med 80 to 89 ms, max 112 to 185 ms, 0 rows lost: ok | caller ok; 32 children queue on the db |

Notes on the table: "ok, borderline" for heavy at 1/8 core is a ratio of 1.13 to 1.25 around a +33 to +58 ms absolute cost on a door that takes 250 to 340 ms; it passes the ratio only because the CPU is slow, and the same door on that machine with a slow disk would not (the disk series were run at full CPU; the two were not combined). `lightfast` (NORMAL, safe against corruption) meets the ratio only with a server holding the db (0.96 to 1.14) and fails without one (1.5 to 2.5: two fsyncs remain when the WAL file is created). So "lean" in the table means `OFF`, with the risk written above.

### Detached or deferred writer (reasoning, not measurement)

Measured inputs only: spawning a detached child from a parent costs the parent 0.3 ms (python `Popen`, `start_new_session`, 30 calls; 0.27 to 0.32 ms median, p90 0.42 to 4.5 ms at 1/8 core); the child's `codescout --version` takes 3.9 to 8.5 ms at idle and 32 ms at 1/8 core (exec and page-in of a 44 MB binary, no db work). The child would then pay the whole write cost measured above (+25 to +49 ms with no server, a lock wait of any length) off the critical path.
- Caller cost: fork and exec of the child are about 0.3 to 1 ms in the caller (Rust `Command` is also `posix_spawn` or fork+exec; not measured in Rust), which meets the ratio limit by a wide margin in every condition, including 32 doors and a slow disk, because the caller no longer waits for fsync or locks.
- Machine so loaded that the child starts after the session ended: the row is written late; its `started_at` is captured before and stays correct, `called_at` is the INSERT time and would be later. Consumers that count rows right after a door call (the probes, the analyze-usage skill, a test that calls the door and then counts) see a race.
- Child killed (the harness kills the process group or the container at session end, an OOM kill, a `timeout`): the row is lost and nothing reports it, where the inline write at least prints a warning on stderr. A child detached with `setsid` survives a process-group kill but not a cgroup or container teardown.
- 32 doors at once start 32 children; they queue on the commit fsyncs as the heavy doors did, but off the critical path (the 32-door round of heavy writes took 1.4 to 4.4 s). Each child needs an exec of a 44 MB binary (4 to 32 ms of CPU each); on a machine already short of CPU that is extra work competing with the session.
- A child that finds the lock held waits for the same 250 ms or 5 s as the inline door and drops the row the same way, but nobody sees the warning.
This candidate removes latency from the answer at the price of reliability of the record; it meets the proposed limit for the answer path in every condition, and fails nothing in the table, but it does not make the row more likely to exist. Not recommended as the first step if the lean inline write is acceptable.

## Candidate summary

- Do not rely on a lighter open alone: it saves about 0.6 ms of about 36 to 49 ms.
- The measured lever is fsync: `synchronous` below FULL and no checkpoint at close. `OFF` meets the ratio in all 8 series (0.97 to 1.06); `NORMAL` only with a server holding the file.
- A short busy timeout (250 ms) bounds the answer delay under a lock holder, at the price of lost rows when the writer holds the lock continuously.
- The cost of the first door call after a fingerprint flip (+0.3 s, +2.7 s without indexes) is not a door cost to limit, but it shows the door should not run `open_db` migrations at all when the server owns the schema.

## Blind spots (what none of this can see)

- One host, noisy (load 24 to 150), btrfs on NVMe. fsync cost depends on the file system and its pending writes: on ext4, xfs, a network disk or an HDD the five fsyncs cost different amounts, and a power-loss-safe disk with a write cache differs again. Individual series differ by up to 14% for identical code and by 2 to 4 times for the same arm between a quiet and a busy minute; medians of n = 20 were used and the maxima are single events.
- The database copy is not the live database: a copy made by `.backup` is compact and freshly written, the live file is fragmented by years of writes, is written by other processes at the moment of the call, and has other cache state. The live file's lock behaviour was read from its logs, not reproduced.
- Slow-machine emulation is a taskset share of one core and writer processes on the same file system: no real slow CPU (frequency scaling was skipped: no `cpulimit`, no root for frequency control, no `perf` or `fio`), no memory pressure, no slow disk hardware. CFS gave the door more than its nominal share at the start of a process, so "1/8 core" was measured by the old door's slowdown (about x7 to x10), not by the nominal fraction.
- The busy-database writers are synthetic: a 1 ms insert loop and fixed-length holds with a 0.1 s gap. A real server writes a row per call with a lock held for one fsync, and its stalls come from the disk. The scenario "writer holds the lock for 5 s" is adversarial, and the busy-timeout bound it shows (5.1 s) is the worst case from the code, not a typical case.
- The lean settings were measured for speed only. Durability after an OS crash, corruption with `synchronous=OFF` after power loss, a leftover WAL read by other tools, and the interaction of a door with `NO_CKPT_ON_CLOSE` and the server's own checkpoints were reasoned from the documentation, not tested.
- The first no-connection series (A1, A1b) were confounded by the WAL that `lightfast` leaves behind for the next arm (the arm after it ran against an existing WAL: 58 ms instead of 80 ms); they were repeated with a normalising close after every call and a rotating order (A1c, A3, A4). A1 and A1b are in `door-cost/res/` but not tabled.
- `light` was slower than `heavy` in several no-connection series (up to 113 vs 90 ms in A3) although the strace shows the same five fsyncs and the replay shows the heavy open costs 0.6 ms. I could not explain it from the trace; the likeliest cause is order and neighbour effects on fsync (a series where the two arms were swapped was not run). No claim is made that the light open is worse; only that it is not better.
- One outlier of 16.6 s (a `lightfast` door in the 5 s hold series), one of 14.8 s (old, series B1 at load 124) and one of 6.0 s (`light250`) were not explained; the first real-size series had a 13 to 14.8 s maximum in four of its five arms at once (old, heavy, lightns, lightfast; load average 124), which points at a host-wide stall, not at the door.
- The Rust spawn cost of a detached child was not measured (a python `Popen` was); the numbers for the detached writer are reasoning from it.
- `scripts/with-slot.sh` leased different target directories for different builds (the first branch build was found to be overwritten by the prototype's in the same slot; the tip was rebuilt and checked for the absence of `DOOR_PROTO_HEAVY`, the prototype for its presence). The binaries used are in `door-cost/bin/` (`new-codescout` = tip `f4f4befab`, `proto-codescout`, and `new-bc3f-codescout`, the previous report's build at `bc3f4dc90`, which lacks the Task 2 change; not used in this wave).

## Cleanup

- Removed: the 448 MB `dd` file and the fsync-loop file, `/dev/shm/doorcost`, the 442 MB backup copy and the copy in `real/proj` (the real-size project keeps its docs, catalog and `.git`, without a db), the replay copy. No hog, `dd`, writer or `strace` process was left (checked with `ps`).
- The prototype worktree `/home/marius/work/claude/codescout/.worktrees/door-proto-20261119` was removed with `scripts/worktree-remove.sh` (exit 0, "no holders"). Its two modified files were first reset (`git checkout -- ...`); the diff above was saved to `door-cost/res/proto.diff`.
- **The scratch branch `scratch/door-proto-20261119` still exists**: `git branch -d` refused ("not fully merged", because `feat/door-usage-20261118` is not merged into `experiments`), and I did not force it. It points at `f4f4befab`, the same commit as `feat/door-usage-20261118` (`git rev-parse` of both, and `git log feat..scratch` is empty), so `git branch -D scratch/door-proto-20261119` loses nothing.
- The feature worktree and the main checkout were not edited; `git status` in the feature worktree is clean at `f4f4befab`.

## Files

- This report. Scripts, raw JSON and traces: `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2/scratchpad/door-cost/` : `bench2.py` (series), `conc.py` (concurrent doors), `flip.py`, `schema_old.py`, `replay.py`, `do_strace.py`, `an_strace.py`, `writer.py`, `spawn.py`, `res/*.json` (every series with the raw call times), `res/proto.diff`, `res/tables.md`, `tr/*.strace`, `bin/` (the three binaries).
