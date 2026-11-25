# Task 4 wave 3: the REAL lean door against the operator's limit, and the WAL it leaves behind

Date: 2026-11-19. Feature branch `feat/door-usage-20261118` at tip `01833a3f1` (checked: `git rev-parse --short HEAD` = 01833a3f1; worktree `git status` clean; nothing edited or committed here; main checkout untouched).
Binaries (all in `door-cost/bin/`, scripts and raw JSON in `door-cost/` and `door-cost/res3/`):

- OLD = `/home/marius/.cache/codescout/self-bin/df0e72e5e42bba4c8b2b339836bb844e/codescout` (never replaced).
- HEAVY = `bin/new-codescout` (tip f4f4befab, kept as third arm for comparison).
- LEAN = `bin/lean-codescout`, a release build of 01833a3f1 (`scripts/with-slot.sh cargo build --release --bin codescout`, slot-0, 1m06s). Checked it is the lean build: `strings` shows `synchronous`, `OFF`, `wal_autocheckpoint` and the embedded sha `01833a3f1`; `grep -c wal_autocheckpoint` gives 2 for lean and 1 for heavy and proto. sha256 3c869bb1...dd5a5 differs from the other three.

Host: 64 cores, btrfs on NVMe, shared with other sessions. Load average (1 min) was 3 to 26 during this wave (recorded per series in the tables). Identical code differs by about 5 to 15 % between runs on this host, so a ratio closer than 1.15 is not distinguishable.

Method common to the series (bench3.py): `codescout call doc '{"action":"get","id":"[[knowledge-horizon]]"}' --project <scratch>` with `XDG_DATA_HOME=<isolated catalog>` and `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`; n = 20 per arm per series (n = 10 for the 5 s lock), arms interleaved with a rotating start, one un-measured warm call per arm, two repeats where a table shows `-r1`/`-r2`. Wall time is from `Popen` to `communicate()` return. Rows written are counted by `session_id = 'door-<pid>'`. Stdout is compared by md5 with the first successful call; exit codes are collected; the "usage record of this call was not written" warning is counted from stderr.
Schema: the scratch `usage.db` already had the server schema (`tool_calls` with `client_name`, checked with `sqlite3 .schema`); the 441 MB copy (`.backup` of the live db, 161 669 rows, `client_name` present, `journal_mode=wal`, `user_version` 676504337) also has it. No lean call printed "no such column". Source `usage.db` was only read by `sqlite3 -readonly ... .backup` (1.5 s).

## Verdict (limit: ratio = added median <= max(10 ms, 25 % of old median); bound = added <= 250 + 100 ms under a lock holder; answer = stdout and exit code identical)

"added" = median(arm) - median(old) in the same series. With old at about 40 ms the ratio limit is 10 ms. HEAVY is shown for comparison.

| condition | old / heavy / lean median (ms) | lean ratio | heavy ratio | lean bound | lean answer | verdict lean |
|---|---|---|---|---|---|---|
| C1 idle, small db, no connection kept open, server-like neighbour between calls | 40.7, 39.3 / 74.2, 72.6 / 39.5, 38.9 | pass (-1.2, -0.4 ms) | FAIL (+33.5, +33.3) | n/a | pass (40/40 rows, 0 mismatches, rc 0) | PASS |
| C1 idle, small db, door only (no neighbour; see note A) | 41.3, 39.6 / 75.4, 66.3 / 39.7, 38.3 | pass (-1.6, -1.3) | FAIL (+34.1, +26.7) | n/a | pass (40/40, 0, rc 0) | PASS (for the short series measured; see C7) |
| C2 connection kept open that has committed a row | 38.5, 39.9 / 47.9, 47.9 / 38.3, 38.3 | pass (-0.2, -1.6) | pass (+9.4, +8.0, inside the 10 ms floor) | n/a | pass (40/40, 0, rc 0) | PASS |
| C3 441 MB db, neighbour | 39.2, 43.2 / 80.0, 75.6 / 38.1, 41.4 | pass (-1.1, -1.8) | FAIL (+40.8, +32.4) | n/a | pass (40/40, 0, rc 0) | PASS |
| C3 441 MB db, door only | 38.7, 43.5 / 68.9, 69.7 / 37.5, 41.4 | pass (-1.2, -2.1) | FAIL (+30.2, +26.2) | n/a | pass (40/40, 0, rc 0) | PASS |
| C4 one core, 1 / 3 / 7 hogs, neighbour | 56.7, 111.8, 222.6 / 91.2, 140.5, 252.5 / 52.7, 103.5, 209.9 | pass (-4.0, -8.3, -12.7) | FAIL at 1 hog (+34.5 vs limit 14.2), FAIL at 3 (+28.7 vs 27.9), pass at 7 | n/a | pass (60/60, 0, rc 0) | PASS |
| C4 one core, 1 / 3 / 7 hogs, connection kept open | 54.6, 112.2, 225.1 / 60.3, 114.0, 220.3 / 52.1, 104.4, 207.9 | pass (-2.5, -7.8, -17.2) | pass (+5.7, +1.8, -4.8) | n/a | pass (60/60, 0, rc 0) | PASS |
| C4 `dd oflag=dsync` loop, neighbour | 39.6, 41.1 / 99.7, 108.7 / 41.4, 39.0 | pass (+1.8, -2.1) | FAIL (+60.1, +67.6) | n/a | pass (40/40, 0, rc 0) | PASS |
| C4 `dd oflag=dsync` loop, connection kept open | 41.3, 42.5 / 54.4, 56.4 / 38.3, 39.4 | pass (-3.0, -3.1) | FAIL (+13.1, +13.9) | n/a | pass (40/40, 0, rc 0) | PASS |
| C4 four 4 KB write+fsync loops, neighbour | 39.5, 41.7 / 110.8, 104.6 / 38.9, 38.5 | pass (-0.6, -3.2) | FAIL (+71.3, +62.9) | n/a | pass (40/40, 0, rc 0) | PASS |
| C5 lock held 0.2 s (hold, 0.1 s gap, repeat) | 38.2 / 228.5 / 213.9 | not the rule here | not the rule here | pass: max call 274.8 ms = old + 236.6 (limit 350) | pass (20/20 rows, 0 mismatches, rc 0) | PASS |
| C5 lock held 1 s, two repeats | 39.4, 41.0 / 1027.6, 1028.2 / 165.8, 286.9 | not the rule here | heavy waits the whole hold (bound FAIL: 1080 ms) | pass: max 292.6 and 292.7 = old + 253.2 and + 251.7 (limit 350) | pass (stdout and rc identical); rows 10/20 and 9/20, 10 and 11 dropped rows each reported as a warning on stderr | PASS (rows are lost by design; every loss reported) |
| C5 lock held 5 s, n = 10 | 38.9 / 4920.5 / 163.6 | not the rule here | heavy waits the whole hold (bound FAIL: 5070 ms) | pass: max 292.0 = old + 253.1 | pass; rows 5/10, 5 warnings | PASS (same) |
| C6 8 and 32 doors at once (3 rounds each) | K=8 wall med: old 60.9 / heavy 196.0 / lean 54.9 (sequential arms), rotated 39.2 / 136.3 / 39.5; K=32: 80.2 / 362.7 / 67.3, rotated 63.1 / 253.2 / 61.2, 63.9 / 236.6 / 60.0 | pass (lean = old within noise) | FAIL (3 to 5 times old at K=32) | not applicable (no lock holder) | pass: rows 24/24, 96/96 (all runs), 0 lost, 0 warnings, rc 0, 0 mismatches | PASS |
| C7 door only, no connection open, no server, lean doors in a row (see below) | old 38.5 -> lean 39.1 at start, 50.8 at 1500 doors, 55.5 at 2000, 72.0 at 5000 | FAIL after about 1100 to 1250 doors (added > 10 ms); passes for the first thousand | n/a | n/a | pass (0 warnings, rc 0, rows complete) | FAIL for a long run of doors with no other connection; pass with a connection kept open (flat 38.5 ms over 1500 doors) |

Read the "FAIL" in the last row together with the section on the WAL below. The rest of the table is a pass for the lean door, with a margin of about -1 to -3 ms against old on an idle host.

Note A (door-only variant): in bench3.py the "door only" variant ends each call with `sqlite3.connect(DB).close()`; a connection that runs no statement never attaches the WAL, so this close is a no-op (I verified this late; it is the same code as wave 2's bench2.py). What cleaned the WAL between lean calls in that variant was, I infer but did not check file by file, the HEAVY arm's checkpoint-at-close (OLD does not touch the db). So in the door-only series the lean door started with 0 to 2 rows of WAL, which is why it is flat there. The case where lean doors follow each other with nothing in between is C7.

## Conditions, one table per condition (generated from `res3/*.json` by `gen3.py`; limit column = max(10, 0.25 x old median))

#### C1 neighbour

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C1-neigh-r1 | 11 -> 16 | old | 20 | 40.7 | 43.9 | 44.5 | - | - | - | - | - | 0 | [0] | 0 |
| C1-neigh-r1 | 11 -> 16 | heavy | 20 | 74.2 | 101.6 | 103.7 | 1.82 | +33.5 | 10.2 | FAIL | 20/20 | 0 | [0] | 0 |
| C1-neigh-r1 | 11 -> 16 | lean | 20 | 39.5 | 41.6 | 47.1 | 0.97 | -1.2 | 10.2 | pass | 20/20 | 0 | [0] | 0 |
| C1-neigh-r2 | 16 -> 15 | old | 20 | 39.3 | 42.3 | 43.5 | - | - | - | - | - | 0 | [0] | 0 |
| C1-neigh-r2 | 16 -> 15 | heavy | 20 | 72.6 | 82.5 | 99.6 | 1.85 | +33.3 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C1-neigh-r2 | 16 -> 15 | lean | 20 | 38.9 | 41.6 | 42.5 | 0.99 | -0.4 | 10.0 | pass | 20/20 | 0 | [0] | 0 |

#### C1 door only

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C1-doorOnly-r1 | 16 -> 17 | old | 20 | 41.3 | 43.8 | 46.4 | - | - | - | - | - | 0 | [0] | 0 |
| C1-doorOnly-r1 | 16 -> 17 | heavy | 20 | 75.4 | 96.3 | 130.8 | 1.83 | +34.1 | 10.3 | FAIL | 20/20 | 0 | [0] | 0 |
| C1-doorOnly-r1 | 16 -> 17 | lean | 20 | 39.7 | 42.0 | 43.4 | 0.96 | -1.6 | 10.3 | pass | 20/20 | 0 | [0] | 0 |
| C1-doorOnly-r2 | 15 -> 15 | old | 20 | 39.6 | 42.5 | 43.5 | - | - | - | - | - | 0 | [0] | 0 |
| C1-doorOnly-r2 | 15 -> 15 | heavy | 20 | 66.3 | 72.4 | 76.4 | 1.67 | +26.7 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C1-doorOnly-r2 | 15 -> 15 | lean | 20 | 38.3 | 40.5 | 42.9 | 0.97 | -1.3 | 10.0 | pass | 20/20 | 0 | [0] | 0 |

#### C2 keeper

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C2-keeper-r1 | 17 -> 16 | old | 20 | 38.5 | 41.2 | 42.1 | - | - | - | - | - | 0 | [0] | 0 |
| C2-keeper-r1 | 17 -> 16 | heavy | 20 | 47.9 | 50.3 | 51.1 | 1.24 | +9.4 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C2-keeper-r1 | 17 -> 16 | lean | 20 | 38.3 | 41.0 | 41.2 | 0.99 | -0.2 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C2-keeper-r2 | 15 -> 15 | old | 20 | 39.9 | 42.4 | 44.3 | - | - | - | - | - | 0 | [0] | 0 |
| C2-keeper-r2 | 15 -> 15 | heavy | 20 | 47.9 | 49.5 | 50.5 | 1.20 | +8.0 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C2-keeper-r2 | 15 -> 15 | lean | 20 | 38.3 | 42.2 | 43.4 | 0.96 | -1.6 | 10.0 | pass | 20/20 | 0 | [0] | 0 |

#### C3 big neighbour

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C3-big-neigh-r1 | 12 -> 13 | old | 20 | 39.2 | 42.9 | 45.8 | - | - | - | - | - | 0 | [0] | 0 |
| C3-big-neigh-r1 | 12 -> 13 | heavy | 20 | 80.0 | 85.6 | 110.0 | 2.04 | +40.8 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C3-big-neigh-r1 | 12 -> 13 | lean | 20 | 38.1 | 41.8 | 51.7 | 0.97 | -1.1 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C3-big-neigh-r2 | 12 -> 11 | old | 20 | 43.2 | 45.1 | 46.2 | - | - | - | - | - | 0 | [0] | 0 |
| C3-big-neigh-r2 | 12 -> 11 | heavy | 20 | 75.6 | 88.0 | 94.7 | 1.75 | +32.4 | 10.8 | FAIL | 20/20 | 0 | [0] | 0 |
| C3-big-neigh-r2 | 12 -> 11 | lean | 20 | 41.4 | 43.3 | 46.9 | 0.96 | -1.8 | 10.8 | pass | 20/20 | 0 | [0] | 0 |

#### C3 big door only

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C3-big-doorOnly-r1 | 13 -> 12 | old | 20 | 38.7 | 42.0 | 42.8 | - | - | - | - | - | 0 | [0] | 0 |
| C3-big-doorOnly-r1 | 13 -> 12 | heavy | 20 | 68.9 | 75.9 | 84.5 | 1.78 | +30.2 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C3-big-doorOnly-r1 | 13 -> 12 | lean | 20 | 37.5 | 39.7 | 41.4 | 0.97 | -1.2 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C3-big-doorOnly-r2 | 11 -> 11 | old | 20 | 43.5 | 48.0 | 50.6 | - | - | - | - | - | 0 | [0] | 0 |
| C3-big-doorOnly-r2 | 11 -> 11 | heavy | 20 | 69.7 | 76.0 | 99.6 | 1.60 | +26.2 | 10.9 | FAIL | 20/20 | 0 | [0] | 0 |
| C3-big-doorOnly-r2 | 11 -> 11 | lean | 20 | 41.4 | 45.5 | 46.9 | 0.95 | -2.1 | 10.9 | pass | 20/20 | 0 | [0] | 0 |

#### C4 cpu neighbour

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C4-cpu1-neigh | 10 -> 10 | old | 20 | 56.7 | 58.9 | 63.3 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu1-neigh | 10 -> 10 | heavy | 20 | 91.2 | 102.7 | 333.8 | 1.61 | +34.5 | 14.2 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-cpu1-neigh | 10 -> 10 | lean | 20 | 52.7 | 57.0 | 59.3 | 0.93 | -4.0 | 14.2 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu3-neigh | 9 -> 9 | old | 20 | 111.8 | 114.2 | 115.7 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu3-neigh | 9 -> 9 | heavy | 20 | 140.5 | 150.8 | 159.1 | 1.26 | +28.7 | 27.9 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-cpu3-neigh | 9 -> 9 | lean | 20 | 103.5 | 105.6 | 106.4 | 0.93 | -8.3 | 27.9 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu7-neigh | 9 -> 9 | old | 20 | 222.6 | 226.0 | 228.0 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu7-neigh | 9 -> 9 | heavy | 20 | 252.5 | 258.7 | 282.7 | 1.13 | +29.9 | 55.6 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu7-neigh | 9 -> 9 | lean | 20 | 209.9 | 213.3 | 214.5 | 0.94 | -12.7 | 55.6 | pass | 20/20 | 0 | [0] | 0 |

#### C4 cpu keeper

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C4-cpu1-keeper | 10 -> 9 | old | 20 | 54.6 | 55.6 | 56.9 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu1-keeper | 10 -> 9 | heavy | 20 | 60.3 | 61.7 | 67.1 | 1.10 | +5.7 | 13.7 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu1-keeper | 10 -> 9 | lean | 20 | 52.1 | 52.7 | 53.5 | 0.95 | -2.5 | 13.7 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu3-keeper | 9 -> 9 | old | 20 | 112.2 | 112.5 | 117.4 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu3-keeper | 9 -> 9 | heavy | 20 | 114.0 | 119.7 | 173.0 | 1.02 | +1.8 | 28.1 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu3-keeper | 9 -> 9 | lean | 20 | 104.4 | 104.7 | 104.8 | 0.93 | -7.8 | 28.1 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu7-keeper | 9 -> 9 | old | 20 | 225.1 | 225.5 | 228.8 | - | - | - | - | - | 0 | [0] | 0 |
| C4-cpu7-keeper | 9 -> 9 | heavy | 20 | 220.3 | 223.2 | 225.0 | 0.98 | -4.8 | 56.3 | pass | 20/20 | 0 | [0] | 0 |
| C4-cpu7-keeper | 9 -> 9 | lean | 20 | 207.9 | 210.9 | 211.1 | 0.92 | -17.2 | 56.3 | pass | 20/20 | 0 | [0] | 0 |

#### C4 dd neighbour

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C4-dd-neigh-r1 | 8 -> 8 | old | 20 | 39.6 | 44.3 | 45.6 | - | - | - | - | - | 0 | [0] | 0 |
| C4-dd-neigh-r1 | 8 -> 8 | heavy | 20 | 99.7 | 107.1 | 116.3 | 2.52 | +60.1 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-dd-neigh-r1 | 8 -> 8 | lean | 20 | 41.4 | 43.1 | 44.4 | 1.05 | +1.8 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C4-dd-neigh-r2 | 8 -> 8 | old | 20 | 41.1 | 42.9 | 43.1 | - | - | - | - | - | 0 | [0] | 0 |
| C4-dd-neigh-r2 | 8 -> 8 | heavy | 20 | 108.7 | 237.4 | 493.7 | 2.64 | +67.6 | 10.3 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-dd-neigh-r2 | 8 -> 8 | lean | 20 | 39.0 | 41.5 | 45.3 | 0.95 | -2.1 | 10.3 | pass | 20/20 | 0 | [0] | 0 |

#### C4 dd keeper

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C4-dd-keeper-r1 | 8 -> 8 | old | 20 | 41.3 | 44.4 | 45.2 | - | - | - | - | - | 0 | [0] | 0 |
| C4-dd-keeper-r1 | 8 -> 8 | heavy | 20 | 54.4 | 60.9 | 67.7 | 1.32 | +13.1 | 10.3 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-dd-keeper-r1 | 8 -> 8 | lean | 20 | 38.3 | 41.7 | 44.3 | 0.93 | -3.0 | 10.3 | pass | 20/20 | 0 | [0] | 0 |
| C4-dd-keeper-r2 | 8 -> 8 | old | 20 | 42.5 | 44.5 | 46.5 | - | - | - | - | - | 0 | [0] | 0 |
| C4-dd-keeper-r2 | 8 -> 8 | heavy | 20 | 56.4 | 65.6 | 71.3 | 1.33 | +13.9 | 10.6 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-dd-keeper-r2 | 8 -> 8 | lean | 20 | 39.4 | 41.4 | 42.9 | 0.93 | -3.1 | 10.6 | pass | 20/20 | 0 | [0] | 0 |

#### C4 fsync x4 neighbour

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C4-fsync4-neigh-r1 | 8 -> 8 | old | 20 | 39.5 | 43.2 | 44.1 | - | - | - | - | - | 0 | [0] | 0 |
| C4-fsync4-neigh-r1 | 8 -> 8 | heavy | 20 | 110.8 | 126.3 | 297.5 | 2.81 | +71.3 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-fsync4-neigh-r1 | 8 -> 8 | lean | 20 | 38.9 | 41.5 | 43.2 | 0.98 | -0.6 | 10.0 | pass | 20/20 | 0 | [0] | 0 |
| C4-fsync4-neigh-r2 | 8 -> 8 | old | 20 | 41.7 | 45.5 | 57.4 | - | - | - | - | - | 0 | [0] | 0 |
| C4-fsync4-neigh-r2 | 8 -> 8 | heavy | 20 | 104.6 | 118.4 | 129.4 | 2.51 | +62.9 | 10.4 | FAIL | 20/20 | 0 | [0] | 0 |
| C4-fsync4-neigh-r2 | 8 -> 8 | lean | 20 | 38.5 | 41.2 | 61.9 | 0.92 | -3.2 | 10.4 | pass | 20/20 | 0 | [0] | 0 |

#### C5 lock

| series | load1 start->end | arm | n | median | p90 | max | med/old | added vs old (ms) | limit (ms) | ratio verdict | rows written | warnings | exit codes | stdout mismatches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C5-lock0.2s | 8 -> 8 | old | 20 | 38.2 | 42.7 | 43.2 | - | - | - | - | - | 0 | [0] | 0 |
| C5-lock0.2s | 8 -> 8 | heavy | 20 | 228.5 | 277.8 | 287.3 | 5.98 | +190.3 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C5-lock0.2s | 8 -> 8 | lean | 20 | 213.9 | 271.5 | 274.8 | 5.60 | +175.7 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C5-lock1s-r1 | 7 -> 6 | old | 20 | 39.4 | 43.5 | 44.1 | - | - | - | - | - | 0 | [0] | 0 |
| C5-lock1s-r1 | 7 -> 6 | heavy | 20 | 1027.6 | 1079.3 | 1079.7 | 26.08 | +988.2 | 10.0 | FAIL | 20/20 | 0 | [0] | 0 |
| C5-lock1s-r1 | 7 -> 6 | lean | 20 | 165.8 | 291.5 | 292.6 | 4.21 | +126.4 | 10.0 | FAIL | 10/20 | 10 | [0] | 0 |
| C5-lock1s-r2 | 6 -> 6 | old | 20 | 41.0 | 44.8 | 47.5 | - | - | - | - | - | 0 | [0] | 0 |
| C5-lock1s-r2 | 6 -> 6 | heavy | 20 | 1028.2 | 1078.9 | 1080.7 | 25.08 | +987.2 | 10.2 | FAIL | 20/20 | 0 | [0] | 0 |
| C5-lock1s-r2 | 6 -> 6 | lean | 20 | 286.9 | 291.8 | 292.7 | 7.00 | +245.9 | 10.2 | FAIL | 9/20 | 11 | [0] | 0 |
| C5-lock5s | 6 -> 8 | old | 10 | 38.9 | 41.4 | 44.2 | - | - | - | - | - | 0 | [0] | 0 |
| C5-lock5s | 6 -> 8 | heavy | 10 | 4920.5 | 5058.0 | 5069.8 | 126.49 | +4881.6 | 10.0 | FAIL | 10/10 | 0 | [0] | 0 |
| C5-lock5s | 6 -> 8 | lean | 10 | 163.6 | 291.5 | 292.0 | 4.21 | +124.7 | 10.0 | FAIL | 5/10 | 5 | [0] | 0 |

#### VERDICT SUMMARY (ratio part only)
C1 neighbour {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C1 door only {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C2 keeper {'heavy': '2/2 pass', 'lean': '2/2 pass'}
C3 big neighbour {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C3 big door only {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C4 cpu neighbour {'heavy': '1/3 pass', 'lean': '3/3 pass'}
C4 cpu keeper {'heavy': '3/3 pass', 'lean': '3/3 pass'}
C4 dd neighbour {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C4 dd keeper {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C4 fsync x4 neighbour {'heavy': '0/2 pass', 'lean': '2/2 pass'}
C5 lock {'heavy': '0/4 pass', 'lean': '0/4 pass'}

#### per-series ratios heavy/old and lean/old
C1 neighbour [(1.82, 0.97), (1.85, 0.99)]
C1 door only [(1.83, 0.96), (1.67, 0.97)]
C2 keeper [(1.24, 0.99), (1.2, 0.96)]
C3 big neighbour [(2.04, 0.97), (1.75, 0.96)]
C3 big door only [(1.78, 0.97), (1.6, 0.95)]
C4 cpu neighbour [(1.61, 0.93), (1.26, 0.93), (1.13, 0.94)]
C4 cpu keeper [(1.1, 0.95), (1.02, 0.93), (0.98, 0.92)]
C4 dd neighbour [(2.52, 1.05), (2.64, 0.95)]
C4 dd keeper [(1.32, 0.93), (1.33, 0.93)]
C4 fsync x4 neighbour [(2.81, 0.98), (2.51, 0.92)]
C5 lock [(5.98, 5.6), (26.08, 4.21), (25.08, 7.0), (126.49, 4.21)]

#### lock bound: per-call latency of lean minus old median, max over calls
C5-lock0.2s old med 38.2 lean med 213.9 lean max 274.8 max-added 236.6 bound 350: pass rows 20 / 20 lost 0 warn 0 rc [0] mism 0 | heavy med 228.5 max 287.3 rows 20
C5-lock1s-r1 old med 39.4 lean med 165.8 lean max 292.6 max-added 253.2 bound 350: pass rows 10 / 20 lost 10 warn 10 rc [0] mism 0 | heavy med 1027.6 max 1079.7 rows 20
C5-lock1s-r2 old med 41.0 lean med 286.9 lean max 292.7 max-added 251.7 bound 350: pass rows 9 / 20 lost 11 warn 11 rc [0] mism 0 | heavy med 1028.2 max 1080.7 rows 20
C5-lock5s old med 38.9 lean med 163.6 lean max 292.0 max-added 253.1 bound 350: pass rows 5 / 10 lost 5 warn 5 rc [0] mism 0 | heavy med 4920.5 max 5069.8 rows 10


Not in the tables, same series: the "neighbour" step (python `sqlite3.connect`, `PRAGMA journal_mode=WAL`, INSERT of a copy of a real `tool_calls` row, commit, close) took a median of 30.6 to 34.5 ms on the idle disk, 55.7 to 62.5 ms under the dsync/fsync loops, between each door call. The neighbour is the last connection, so each close checkpoints and removes the WAL; the door therefore always met an empty database WAL in the neighbour variant, and the neighbour absorbed whatever the previous lean call left.

Lean being 1 to 3 ms (up to 17 ms under 7 hogs) BELOW old in most rows is not an effect of the row: OLD and LEAN are different builds, and the lean binary differs in size from the heavy one (44 447 168 against 44 628 320 bytes; I did not check the old binary's size). I cannot attribute the difference; I only claim lean adds no visible cost over old in these conditions.

## C7. The WAL the door leaves behind (new cost of the lean design)

The lean door sets `wal_autocheckpoint=0` and does not checkpoint at close, so after its last connection closes the `-wal` file stays and holds every door row.

### Growth of the file and of the door latency

2000 sequential lean doors against a copy of the small scratch db (no neighbour, no server, no keeper, `wal7.py`, 7 runs: A1 to A4, B1, D1, D2); the WAL sizes below were identical in every run:

| doors | `usage.db-wal` bytes | `-shm` bytes | `usage.db` bytes |
|---|---|---|---|
| 1 | 16 512 | 32 768 | 917 504 (unchanged) |
| 10 | 164 832 | 32 768 | 917 504 |
| 100 | 1 796 352 | 32 768 | 917 504 |
| 500 | 9 026 952 | 32 768 | 917 504 |
| 1000 | 18 115 672 | 65 536 | 917 504 |
| 1500 | 27 138 472 | 65 536 | 917 504 |
| 2000 | 36 165 392 | 98 304 | 917 504 |

About 18.1 KB per door call (small db) and 18.6 KB (441 MB copy: 37 158 312 bytes at 2000). The db file itself never changes: nothing is checkpointed.

Door latency over the series, median per 200 doors, small db, seven runs (`res3/small7-*.json`; the numbers are the A3 run, the others agree within about 1 to 3 ms; two runs show one 200-block at 77 to 84 ms, a host stall I did not explain):

| doors | 1-200 | 201-400 | 401-600 | 601-800 | 801-1000 | 1001-1200 | 1201-1400 | 1401-1600 | 1601-1800 | 1801-2000 |
|---|---|---|---|---|---|---|---|---|---|---|
| median (ms) | 40.6 | 40.9 | 43.6 | 45.0 | 46.8 | 49.0 | 49.7 | 51.8 | 53.5 | 55.5 |

The latency grows with the WAL, close to linearly. 441 MB copy (A1/B1/D1): 40.0, 41.8, 42.9, 45.3, 47.3, 49.0, 50.7, 52.0, 53.8, 55.7 (same curve: the size of the main db does not matter, the size of the WAL does). A longer series (`leanlong2.py`, 5000 doors, per-500 medians, small db, load 2 to 6, old at 38.6 ms in a 5000-call series): 40.3, 44.5, 48.9, 52.2, 55.6, 59.0, 62.0, 65.4, 68.3, 72.0 ms with the WAL at 9.0, 18.1, 27.1, 36.2, 45.2, 54.3, 63.3, 72.4, 81.5, 90.6 MB. That is about +6.5 ms per 1000 doors, 0.36 ms per MB of WAL; at 5000 doors the door costs 1.85 times old.

Cause, verified (`cause7.py`): after 1500 doors (WAL 27.4 MB) lean/old = 50.8 / 38.5 ms; after `PRAGMA wal_checkpoint(TRUNCATE)` and close (WAL gone) the same pair is 39.6 / 38.4 ms. So the growth is the cost of opening a database that has a leftover WAL and no open connection (the WAL index is rebuilt by reading the WAL at every open), not a property of the call count. I did not time the recovery inside the door separately; this is attribution from the on/off experiment above.

With a connection kept open the growth does not happen (`keeper7.py`): a python connection that committed one row and stayed open, 1500 lean doors, median per 200 doors: 38.5, 38.8, 38.4, 38.6, 38.6, 38.9, 38.5, 38.5 ms, with the WAL at 27.2 MB at the end (the open connection holds the shared WAL index, so the door does not rebuild it). That connection's own next commit took 24.3 ms and merged all 6598 frames (PASSIVE checkpoint after it reported 6598/6598) but the WAL file stayed at 27.2 MB; doors after it: 37.8 ms. Closing that connection (the last one) checkpointed and removed the WAL.

Ratio limit against this series: with old at about 39 ms the limit is +10 ms; the lean door crosses it at about 1100 to 1250 consecutive doors (WAL about 20 to 23 MB). For a user who runs doors with no server or other connection ever opening the db, the lean door has no upper bound on WAL size or latency; I measured to 5000 doors and did not extrapolate further. Any close of a last connection that runs a statement on the db (the server at shutdown, or a heavy `open_db`) checkpoints and removes the WAL.

### First server open after the doors (python `sqlite3.connect` + `PRAGMA journal_mode=WAL` + one INSERT + commit + close)

| state | runs | total (ms) | `PRAGMA journal_mode=WAL` | commit | close |
|---|---|---|---|---|---|
| small db, no leftover WAL (control) | 5 | 31.5, 31.7, 32.0, 32.6, 35.9 (median 32.0) | 0.4 to 0.5 | 15.2 to 15.8 | 15.4 to 19.2 |
| small db after 2000 doors, 36.2 MB WAL, `os.sync()` before the server step (D1, D2) | 2 | 45.2, 38.3 | 12.9, 13.7 | 25.2, 17.6 | 6.8, 6.6 |
| small db after 2000 doors, no sync before the server step (A3, A4) | 2 | 38.1, 47.9 | 12.6, 13.9 | 18.6, 27.3 | 6.7, 6.4 |
| small db after 2000 doors, runs before my sync fix (A1, A2, B1; the 0.9 MB restore was not synced) | 3 | 263.1, 45.5, 39.2 | 13.2, 12.7, 13.1 | 241.7, 26.1, 19.5 | 6.6, 6.5, 6.4 |
| 441 MB db, no leftover WAL (control) | 4 | 23.6, 23.6, 23.3, 23.3 (median 23.4) | 0.5 | 10.1 to 10.2 | 10.7 to 10.9 |
| 441 MB db after 2000 doors, 37.2 MB WAL (A1 no sync, B1 and D1 sync) | 3 | 47.5, 39.0, 39.6 | 21.8, 14.1, 13.8 | 17.3, 17.5, 18.5 | 6.7 to 7.6 |
| small db after 5000 doors, 90.6 MB WAL | 1 | 70.0 | 33.1 | 20.5 (insert+commit) | 16.2 |

So the first server open after 2000 doors costs about +6 to +16 ms over the control (small db 38 to 48 against 32; 441 MB db 39 to 47 against 23.4), growing with the WAL (+38 ms at 90 MB); the WAL is gone after that close in every run, and `integrity_check` was ok afterwards. The A1 run's 263 ms commit is excluded from the comparison: A1, A2 and B1 predate a fix of my own script (the restore of the 0.9 MB copy had not been synced, so the first fsync paid for it; the same effect gave a 745 ms commit in a first control run, which I discarded). The runs where the series ended seconds earlier and nothing was synced (A3, A4) are not clearly slower than the synced ones (D1, D2), so the lean door's `synchronous=OFF` data being still dirty in the page cache did not show up as a server cost here; I cannot see what a larger dirty backlog would do.

### Readers while a leftover WAL exists (441 MB copy, 2000 doors, B1; small db, 2000 doors, B1)

| check | small db | 441 MB copy |
|---|---|---|
| rows at start | 3343 | 161 669 |
| `sqlite3 -readonly <db> "select count(*) from tool_calls"` with the leftover WAL | 5343 (start + 2000, doors visible), 40.7 ms | 163 669 (start + 2000), 51.2 ms |
| `cp usage.db` alone, then count on the copy | 3343 (all 2000 door rows missing) | 161 669 (all 2000 missing) |

Door rows are visible to every reader that goes through the db (sqlite opens the WAL itself) and invisible to a plain copy of `usage.db` without `-wal`: the difference is the whole door history since the last checkpoint. Anything that archives or ships `usage.db` by file copy would lose the door rows. A 441 MB db size is unchanged by the doors (443 658 240 bytes after 2000 doors), nothing is merged.

## Integrity smoke (condition 8)

`PRAGMA integrity_check` (and `quick_check`) on every scratch database the lean door wrote into, all `ok`:

- small scratch db after 32 doors at once x3, two 1 s / 5 s lock-holder runs and 300 sequential doors, taken with a 5.4 MB leftover WAL present (`sqlite3 -readonly`): ok; after `wal_checkpoint(TRUNCATE)`: ok; 3747 rows.
- 441 MB copy after 300 sequential lean doors and a 5.6 MB leftover WAL, same procedure: ok; 161 969 rows (161 669 + 300). Also ok: (explicit `integrity_check` on the 5000-door small db after the server open that merged its 90.6 MB WAL: ok). The wal7 runs themselves did not run `integrity_check`; for them only the row counts were compared (start + 2000 + 1 server row).
- kill -9, process kill (an OS crash cannot be tested): `kill8.py`: 200 lean doors, 100 sequential with a kill at a random 3 to 45 ms in half of them and 100 in batches of 8 with 3 random kills per batch: 124 completed (rc 0), 76 killed (rc -9); 124/124 completed doors left their row, 2 of the 76 killed doors had already committed; `integrity_check` ok, `quick_check` ok, rows 3469 = 3343 + 124 + 2. Then `kill8b.py` twice, 200 sequential doors each, every one killed at a random 30 to 46 ms (around the commit): run 1 102 completed + 98 killed, 33 of the killed had a row, integrity ok, 3478 rows = 3343 + 102 + 33; run 2 103 + 97, 33 killed rows, integrity ok, 3479 rows = 3343 + 103 + 33. A killed door therefore either wrote its whole row or none; no partial or duplicate row, no corruption, and the next doors worked. This does not cover a power loss or kernel crash with `synchronous=OFF`: there the OS can lose or tear the WAL tail and even the leftover WAL of earlier doors; sqlite recovers to the last intact frame, but I did not test it and cannot see it.

## Answer check (stdout and exit code)

In every series of every table: exit code 0 for all arms in all calls; stdout md5 identical to the first successful call in all calls of all arms (0 mismatches). Under the lock holders the lean door's stdout and exit code were identical to old and it printed `WARN codescout::cli::call: the usage record of this call was not written: database is locked: Error code 5: database is locked` on stderr for every dropped row: 10 of 20 and 11 of 20 at 1 s, 5 of 10 at 5 s, none at 0.2 s (it waited and wrote). Rows written plus rows lost equals calls in every series (e.g. 9 + 11 = 20; 5 + 5 = 10; 6 + 4 = 10 in the integrity run, 0 + 10 against a 5 s holder in the integrity run).

## Blind spots

- OLD and LEAN are different builds; "lean below old by 1 to 3 ms" is not attributable to the row. Everything is on one host (btrfs on NVMe, shared with other sessions); ratios within about 1.15 are not distinguishable.
- No power-loss or kernel-crash test was possible. `synchronous=OFF` data and the WAL tail rely on the OS; only a process kill was tested.
- The "server" is a python sqlite3 stand-in, not the real server; it does not have the real server's PRAGMAs (strings in the binary show `synchronous NORMAL` and `journal_mode WAL`; I did not verify the real server's autocheckpoint, journal_size_limit or when it opens and closes). In C7 "the server next opens it and the WAL is gone" and "a connection kept open keeps the door fast" are shown for the python stand-in. Whether the real server keeps a connection open between MCP calls, and how often a door runs with no server up, decides how often the door meets a large leftover WAL; I did not measure that. The wave 2 note on the live logs (usage-lock-holds, usage-dropped-rows) was not re-read.
- The door-only variant did not normalise the WAL (note A); only the heavy arm's close did. A series of lean doors with nothing between them is only in C7.
- C6 (concurrent doors) in the first four runs ran the arms one after another, not interleaved (old, heavy, lean), which flattered the arm that ran last under a drifting load; I added rotated runs (lean first) and two more rounds under a quiet host: lean = old within 5 % in every rotated run (K=32: 60.0 / 63.9, 61.2 / 63.1, 138.3 / 140.0, 116.3 / 115.5). Absolute K=32 walls doubled between the early and late runs while load was low (host state), so only the within-run ratios mean anything. One C6 row shows `rows=1/0` for old: a pid reuse matched an old door-<pid> session id from an earlier arm.
- Stalls: four lean doors in the pre-raw 2000-door runs took 1.08, 1.40, 3.14 and 4.77 s (call 1417 in A4 was 4770.7 ms; load at the start of those series was 8 to 26), and two 200-blocks had medians of 77 and 84 ms; 0 stalls above 300 ms in 6000 lean doors on the 441 MB copy, none in 5000 lean doors at load 2 to 6, and none in 5000 old doors (max 52.0 ms, load 5 to 9). The 4.77 s call cannot be a busy wait (the busy timeout is 250 ms), and I could not reproduce or explain it; I do not know whether it is the host or the door. A reader of the numbers should not read "max" in the 2000-door rows as a limit.
- The 441 MB copy is a point-in-time `.backup` of a live database (161 669 rows); the lean door only INSERTs, so the size of the main db did not move the cost; a db whose `tool_calls` hot rows are not in cache was not tested.
- The ratio verdict uses the first 20 calls of each series and ignores the p90 and max columns, which are in the tables. The lock bound uses the maximum single call of the lean arm against the median of old in the same series.
- One door row from a killed door that did not reach the commit is simply lost; that is by design and not counted as a defect here.

## Cleanup

All hogs, `dd` loops, fsync loops and writers stopped (`ps` shows none). Removed the 441 MB copy (`real/big.db`, `real/proj/.codescout/usage.db*`) and `cp-only.db`. Kept: the 0.9 MB `small.db`, `bin/lean-codescout` and the other binaries, and all scripts (`bench3.py`, `conc3.py`, `wal7.py`, `cause7.py`, `keeper7.py`, `kill8.py`, `kill8b.py`, `leanlong2.py`, `oldlong.py`, `srv90.py`, `gen3.py`, `gen3b.py`, `gen7.py`) and raw JSON in `res3/`. Nothing was written to `/home/marius/work/claude/codescout/.codescout/usage.db` (the `.backup` source was opened `-readonly`) and that project was never used as `--project`.

## Files

Scratch dir: `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2/scratchpad/door-cost/` (`res3/*.json`, `res3/tables.md`, `res3/C6.txt`, `res3/C6-rotated.txt`).


## Wave 3b (tip f92b4db4b): LEAN2 with the bounded synced checkpoint

Date: 2026-11-19. Tip `f92b4db4b` (checked: `git rev-parse --short HEAD`; worktree `git status` clean, nothing edited or committed). Release build (slot-0, 1m08s) copied at once to `door-cost/bin/lean2-codescout`. Checks: the binary contains the sha `f92b4db4b` (7 matches; 0 for `01833a3f1`), `grep -ac wal_checkpoint` gives 3 (LEAN1: 2) and `wal_autocheckpoint` 2 (both). Arms: OLD = pre-change binary, LEAN1 = `bin/lean-codescout` (01833a3f1), LEAN2 = `bin/lean2-codescout`. Scripts and raw JSON in `door-cost/`: `series7b.py`, `an7b.py`, `an7c.py`, `srv7b.py`, `big7b.py`, `lock7b.py`, `lock7c.py`, `writer2.py`, `res3/b7-series.json`.

### 7b. 5000 sequential doors, no neighbour, no server, no connection kept open (small db with the current schema)

Method: one database copy per arm (stash files swapped into the scratch project between blocks, db + `-wal` + `-shm` together); blocks of 250 calls run in rotating order (OLD, LEAN1, LEAN2 first in turn) so load drift hits all arms alike; 20 blocks per arm; load average per block 7 to 15. OLD has no database state. Exit codes 0 for all arms in all calls; 0 warnings for either lean arm; rows are complete (both databases hold 8343 = 3343 + 5000 rows).

`usage.db-wal` size in bytes after N doors:

| doors | LEAN1 | LEAN2 |
|---|---|---|
| 100 | 1 796 352 | 1 796 352 |
| 250 | 4 461 992 | 251 352 (checkpoint ran at call 230) |
| 500 | 9 026 952 | 613 912 |
| 1000 | 18 115 672 | 1 301 952 |
| 2000 | 36 165 392 | 2 533 832 |
| 5000 | 90 553 512 | 2 224 832 |

LEAN2 WAL ceiling over the whole series (sampled every 10 calls): 4 194 192 bytes (4 MiB). The WAL was reset 21 times in 5000 calls, every 230 doors (240 now and then), to between 0 and 115 KB.

Door latency per 250-call block, median (ms); p90 and max are in the raw JSON and summarised below:

| block (doors) | OLD | LEAN1 | LEAN2 |
|---|---|---|---|
| 1-250 | 39.0 | 40.1 | 39.3 |
| 251-500 | 39.3 | 41.9 | 39.3 |
| 501-750 | 39.3 | 44.8 | 38.6 |
| 751-1000 | 39.6 | 46.1 | 39.2 |
| 1001-1250 | 39.0 | 48.5 | 39.5 |
| 1251-1500 | 40.3 | 51.1 | 40.3 |
| 1501-1750 | 39.1 | 52.3 | 39.9 |
| 1751-2000 | 38.9 | 53.4 | 39.7 |
| 2001-2250 | 38.9 | 54.9 | 39.9 |
| 2251-2500 | 39.1 | 56.6 | 40.2 |
| 2501-2750 | 38.8 | 58.9 | 39.1 |
| 2751-3000 | 39.3 | 60.1 | 39.4 |
| 3001-3250 | 39.3 | 61.5 | 39.3 |
| 3251-3500 | 38.6 | 64.1 | 39.1 |
| 3501-3750 | 38.7 | 64.3 | 38.8 |
| 3751-4000 | 38.9 | 66.2 | 38.8 |
| 4001-4250 | 38.4 | 67.6 | 39.1 |
| 4251-4500 | 39.0 | 69.7 | 39.3 |
| 4501-4750 | 38.9 | 71.5 | 39.5 |
| 4751-5000 | 38.6 | 73.9 | 40.0 |

Whole series (median / p90 / max, ms): OLD 39.0 / 42.4 / 54.7; LEAN1 58.0 / 70.6 / 80.5; LEAN2 39.4 / 42.5 / 417.1.

Ratio limit (added median over OLD in the same block, against max(10 ms, 25 % of OLD) = 10 ms): LEAN2 added -0.7 to +1.4 ms in every block (20 of 20 blocks pass; the largest added p90 over OLD's p90 in a block is +1.3 ms). LEAN1 added +1.1 to +35.3 ms: 5 of 20 blocks pass, crossing the limit in block 6 (about doors 1250 to 1500), and is 1.9 times OLD at 5000 doors (73.9 against 38.6 in the last block). So at 5000 calls: LEAN2 / OLD = 1.04 (40.0 / 38.6, last block) or 1.01 over the series (39.4 / 39.0); LEAN1 / OLD = 1.91 in the last block (73.9 / 38.6), 1.49 over the series (58.0 / 39.0). LEAN2 stays flat and under the limit in every block by median; the ratio limit is not stated for single calls.

Checkpoint spike (LEAN2): the WAL drops in 21 windows of 10 calls; only one call above 60 ms (80 ms) fell outside a checkpoint window. Per window the slowest call was 54 to 83 ms in 12 windows (+15 to +45 ms over the LEAN2 median of 39.4) and 220 to 417 ms in 9 windows (median 265 ms: 240, 276, 265, 221, 276, 257, 404, 417, 238; +180 to +378 ms). The pattern is bimodal and about one in 2.3 checkpoints is the big kind  These large spikes are not a bound violation (no lock holder, the door's busy timeout is not involved) but a door call that takes 220 to 417 ms once in about 550 calls (9 per 5000) is a visible tail the previous design did not have; p90 and the block medians do not show it. I did not find the cause of the large mode (the checkpoint is synced, so an fsync of the db and the WAL on btrfs is the likely reason; not isolated).

First server stand-in open afterwards (python `connect` + `PRAGMA journal_mode=WAL` + one INSERT + commit + close, on a copy of the state each arm left): LEAN2 (2.2 MB WAL left) 17.5 ms total (pragma 1.2, insert+commit 5.0, close 11.2); LEAN1 (90.6 MB WAL) 68.7 ms (pragma 32.2, insert+commit 19.1, close 17.1); control, fresh small db with no WAL, four runs 27.5, 27.7, 28.2, 32.4 ms. The LEAN2 open is below the control (the database file was already checkpointed by the door, so the server's commit has less to do); I do not claim more than that it is not above the control. The WAL was gone after each close; `PRAGMA integrity_check` before and after: ok; row counts 8343 before and 8344 after for both.

### 7c. 441 MB `.backup` copy, LEAN2

Fresh `.backup` of the live database (read-only source; 445 247 488 bytes, 161 993 rows), 1000 sequential LEAN2 doors in blocks of 250 alternated with 250-call OLD blocks, load 5 to 10. LEAN2 per block (median / p90 / max ms): 39.5 / 42.8 / 63.1; 39.6 / 42.5 / 68.1; 39.8 / 42.4 / 56.1; 39.4 / 42.9 / 55.7. OLD blocks: 39.0 / 42.4 / 44.5; 38.9 / 42.4 / 51.6; 40.0 / 43.5 / 50.0; 39.0 / 42.2 / 45.7. Overall LEAN2 39.5 / 42.7 / 68.1, OLD 39.2 / 42.7 / 51.6 (added +0.3 ms; limit 10 ms: pass). WAL after 100, 250, 500, 1000 LEAN2 doors: 1 866 392, 424 392, 856 992, 1 701 592 bytes; ceiling 4 194 192. Four checkpoints ran (230, 460, 690, 920); the largest call was 68 ms (no 200+ ms spike in these four). 0 warnings, exit codes 0, rows exact (162 993 = 161 993 + 1000), `integrity_check` ok. The copy was deleted afterwards.

### 7d. Lock holder against LEAN2 with a checkpoint due

Procedure (`lock7b.py`, `lock7c.py`): small db, pre-filled with 300 LEAN1 doors so the WAL was 5 388 992 bytes (past 4 MiB); a python writer holds `BEGIN IMMEDIATE` for 1 s with 0.1 s gaps; then 300 LEAN2 doors alternate with 300 OLD calls (OLD does not touch the db). Two variants: (b) the writer inserts one small row per hold; (c) `writer2.py` replaces a 4.5 MB row in every hold and disables its own autocheckpoint, so about 4.5 MB of new WAL arrives with every commit and a checkpoint is due at essentially every LEAN2 call that gets the lock.

| variant | OLD median / max | LEAN2 median / p90 / max | slowest LEAN2 call vs OLD median + 250 + 100 | rows written / lost / warnings printed | exit codes | stdout mismatches vs OLD |
|---|---|---|---|---|---|---|
| (b) small-row writer, WAL 5.4 MB at start | 39.0 / 50.3 | 290.7 / 293.0 / 301.0 | 301.0 ms = OLD + 262.0; bound 389.0 ms: pass | 75 / 225 / 225 | 0 and 0 | 0 |
| (c) 4.5 MB-per-hold writer, checkpoint due on each call | 39.0 / 49.8 | 290.7 / 292.9 / 300.6 | 300.6 ms = OLD + 261.6; bound 389.0 ms: pass | 75 / 225 / 225 | 0 and 0 | 0 |

Rows written plus lost equals 300 in both; every lost row printed the warning "the usage record of this call was not written: database is locked: Error code 5: database is locked". In (c) the WAL file dropped 74 times between calls (each of the calls that got the lock merged and reset it), so the checkpoint did run under contention; in (b) the pre-filled WAL was merged at the first call (WAL 0 after it) and never reached 4 MiB again. The calls that hit the held lock did not take longer than the old 250 ms wait (the slowest in both variants is 301 ms). The 75 % loss rate comes from the 1.0 s hold with a 0.1 s gap and a 250 ms busy timeout, (wave 3 with a 1 s holder and 20 calls per run lost 50 to 55 %; 300 calls here lost 75 %, so the loss rate is not comparable between those runs and I did not investigate why). `integrity_check` ok after both.

### Integrity (item 5)

`PRAGMA integrity_check` ok on every scratch database LEAN2 wrote into: the 5000-door small db (before the server open with its leftover WAL, and after), the 441 MB copy after 1000 doors, and the small db after each lock-holder run (b and c). The smoke run of `series7b.py` with 250 calls had its databases overwritten by the full run. Process-kill and power-loss tests were not repeated for LEAN2 (the wave 3 kill tests used LEAN1; the checkpoint is new code that those did not exercise).

### Blind spots of wave 3b

- The checkpoint spike, the large mode in particular, is one host and one file system (btrfs on NVMe, load 5 to 15); I did not isolate its cause and do not know whether it would appear on a different file system, or at a lower or higher rate under disk contention (the dsync and fsync load tests of wave 3 were not repeated for LEAN2).
- The 4 MiB threshold and the 230-door period are read from the series, not from the source; I did not read the implementation.
- The lock-holder check shows no extra wait beyond the 250 ms busy timeout; it does not show what a checkpoint costs when it fails on a reader (the writer is another process holding the write lock, not a long reader). A long read transaction that pins old frames was not tested.
- The ratio verdict is by block median; the tail (9 calls of 220 to 417 ms in 5000) is outside what the ratio limit measures.
- The server stand-in is python sqlite3, not the real server.
- OLD and the lean binaries are different builds; differences of 1 ms are not attributable.
- No power-loss or kernel-crash test; no `kill -9` test of LEAN2 mid-checkpoint.

### Cleanup (wave 3b)

The 441 MB copy, `stash7b/` and the control copies were removed; the writer processes were killed in each script (no `writer`/hog processes remain); nothing written to the live `usage.db` (the `.backup` source was opened `-readonly`); the feature worktree is clean at f92b4db4b.


## Wave 3c (tip 64e828d91)

Date: 2026-11-19. Tip `64e828d91` (code commit `057af7432`; checked: `git rev-parse --short HEAD`; worktree `git status` clean, nothing edited or committed). Release build copied to `door-cost/bin/lean3-codescout`. Note on the build: `scripts/with-slot.sh` leased slot-1 this time; my first copy (from slot-0) was the stale LEAN2 binary (same sha256 as `lean2-codescout`, embedded sha `f92b4db4b`). I caught it by `grep -ac`, re-ran the build to find the slot, and copied from `/var/cache/codescout-gate-ram/pool/slot-1/release/codescout`. The final `lean3-codescout` embeds `64e828d91` (7 matches, 0 for `f92b4db4b`), contains `wal_checkpoint` (3 matches), is 44 694 048 bytes (LEAN2: 44 478 784) and has a different sha256. Arms: OLD (pre-change), LEAN2 (`bin/lean2-codescout`, f92b4db4b), LEAN3. Scripts and raw JSON in `door-cost/` (`series7c.py`, `an7d.py`, `mixed7c.py`, `reader7c.py`, `writer20.py`, `big7c.py`, `lock7d.py`, `lock7e.py`, `sub7c.py`, `kill8c.py`, `kill8d.py`, `srv7c.py`; `res3/b7c-series.json`).

### 2c. 5000 sequential doors, no neighbour, no server, no connection kept open (small db)

Same method as 7b: one db copy per arm, stash files swapped in per block, blocks of 250 in rotating order, load average per block 12 to 35 (the host was busier than in 3b). Exit codes 0 in all calls; 0 warnings; both lean databases hold 8343 rows (3343 + 5000); the WAL size was recorded after every call.

WAL size (bytes) after N doors, identical for LEAN2 and LEAN3: 100: 1 796 352; 250: 251 352; 500: 613 912; 1000: 1 301 952; 2000: 2 533 832; 5000: 2 224 832. Ceiling over the whole series: 4 194 192 bytes (4 MiB) for both; 21 checkpoints each, spaced 229 to 235 doors apart.

Block medians (ms, 250 doors per block):

| block | OLD | LEAN2 | LEAN3 |
|---|---|---|---|
| 1 | 38.7 | 39.5 | 38.7 |
| 2 | 39.0 | 39.5 | 38.5 |
| 3 | 38.6 | 39.4 | 39.2 |
| 4 | 38.6 | 39.3 | 38.7 |
| 5 | 39.0 | 40.4 | 39.1 |
| 6 | 39.0 | 40.3 | 38.8 |
| 7 | 38.9 | 40.8 | 40.0 |
| 8 | 38.8 | 39.8 | 38.7 |
| 9 | 39.1 | 39.7 | 39.1 |
| 10 | 38.9 | 40.6 | 38.9 |
| 11 | 39.3 | 39.7 | 38.8 |
| 12 | 39.1 | 55.9 | 39.5 |
| 13 | 65.1 | 42.6 | 39.8 |
| 14 | 39.5 | 40.7 | 39.8 |
| 15 | 39.5 | 41.2 | 39.7 |
| 16 | 39.3 | 39.3 | 39.2 |
| 17 | 42.1 | 40.9 | 40.9 |
| 18 | 59.2 | 40.5 | 60.7 |
| 19 | 39.4 | 40.7 | 40.0 |
| 20 | 38.8 | 40.5 | 39.5 |

Whole series (median / p90 / max, ms): OLD 39.4 / 49.4 / 143.5; LEAN2 40.3 / 44.6 / 892.1; LEAN3 39.4 / 43.4 / 523.5.
Ratio against the limit (added block median over OLD's block median against max(10 ms, 25 % of OLD) = 10 ms): LEAN3 passes 20 of 20 blocks (added -0.5 to +1.1 ms in the 18 quiet blocks where OLD's median is under 45 ms; blocks 13 and 18 are host disturbances that hit one arm inside the block: OLD 65.1 in block 13, OLD 59.2 and LEAN3 60.7 in block 18). LEAN2 passes 19 of 20; its only fail is block 12 (+16.8 ms, its own median 55.9 while OLD and LEAN3 were 39.1 and 39.5 in that block), a one-block disturbance, not a trend (blocks 13 to 20 are back at 40 to 42 ms). Ratio LEAN3 / OLD / LEAN2 in the last block: 39.5 / 38.8 / 40.5 ms = 1.02 for LEAN3, 1.04 for LEAN2; over the series: 39.4 / 39.4 / 40.3 = 1.00 and 1.02. Differences of 1 ms are inside the host noise (identical code differs by that much between blocks); LEAN3 stays flat and under the limit by block median in every block.

Checkpoint spike (the call during which the WAL file dropped; 21 per arm): LEAN3: median 173.6 ms, min 55.7, max 523.5; 13 spikes above 150 ms (median 252.7 ms, +213 ms over the arm median) and 8 below (median 60.1 ms, +21 ms). LEAN2: median 178.4, min 57.6, max 892.1; 11 above 150 ms (median 238.7) and 10 below (median 63.8). The two arms have the same bimodal shape (a +15 to +45 ms mode and a +180 to +500 ms mode); I see no change of the spike from the busy_timeout(0) change in this series. The cause of the large mode was not isolated (3b: probably the synced TRUNCATE on btrfs).

Does the new `synchronous=NORMAL` (WAL present and non-empty at open) add a visible cost? Calls +1 to +3 after a checkpoint (63 calls per arm): LEAN3 median 38.0 ms (p90 41.6) against 39.4 ms (p90 43.3) for the other 4916 calls; LEAN2 39.8 against 40.3 ms. So no visible cost; the first call after a checkpoint is not slower (LEAN3 call +1: median 38.0, max 59.7). What this cannot see: the TRUNCATE leaves a zero-byte WAL, so the call right after a checkpoint opens with an empty WAL and runs under `synchronous=OFF`, and the log is not "restarted" in the sense of a header re-sync in this series; the NORMAL path is in force for the other 230 calls of each cycle, and over the series the LEAN3 median equals OLD (39.4 / 39.4 ms). The log-restart header sync itself (a log that is fully merged but not truncated, with a writer starting a new one) did not occur in this series, so I did not measure that single sync; the reader check below and the series medians cover NORMAL's steady-state cost only.

First server stand-in open after 5000 doors (python `connect` + `PRAGMA journal_mode=WAL` + INSERT + commit + close): LEAN2 18.4 ms, LEAN3 18.2 ms (both left a 2.2 MB WAL); controls 28.0 to 29.1 ms; `integrity_check` before and after: ok; 8343 then 8344 rows.

### 3c. Mixed series: server stand-in after every 5th door call, 1000 doors

Arms alternate in blocks of 50 doors (rotating order); the stand-in (open, `PRAGMA journal_mode=WAL`, one INSERT, commit, close) runs on the arm's database after every 5th door call, so a door meets 0 to 4 rows of WAL (the stand-in's close checkpoints and removes the WAL). Load 5 to 15.

| arm | median / p90 / max (ms) | rows written | warnings | exit codes | stdout mismatches | WAL max (bytes) | integrity |
|---|---|---|---|---|---|---|---|
| OLD | 39.3 / 43.0 / 50.3 | - | 0 | 0 | 0 | - | - |
| LEAN2 | 39.3 / 42.7 / 58.1 | 1000/1000 | 0 | 0 | 0 | 127 752 | ok |
| LEAN3 | 38.5 / 41.3 / 45.6 | 1000/1000 | 0 | 0 | 0 | 127 752 | ok |

Added over OLD: LEAN3 -0.8 ms, LEAN2 0.0 ms (limit 10 ms): pass. No checkpoint was due (WAL stays under 128 KB), so this series cannot see the checkpoint; 4543 rows per database = 3343 + 1000 + 200.

### 4c. Reader check: a read transaction open for the whole run

Procedure (`reader7c.py`): a python connection runs `BEGIN; SELECT count(*) FROM tool_calls` and stays open for the whole run (its snapshot predates the pre-fill); a second connection with `wal_autocheckpoint=0` inserts two 2.6 MB rows (WAL 5 281 872 bytes at the start, 5 710 352 after the first door), then closes; a python writer process (`writer20.py`: `timeout=0`, autocommit INSERT every 20 ms, `wal_autocheckpoint=0`) runs concurrently; then 300 sequential doors of the arm alternate with 300 OLD calls (OLD does not touch the db). A fourth run with no lean arm (only the 300 OLD calls) gives the writer's baseline. Load 2 to 5.

| run | OLD median | arm median / p90 / max (ms) | calls slower than OLD median + 250 ms | + 350 ms | rows written | warnings | exit codes | stdout mismatches | writer "database is locked" | WAL bytes at end |
|---|---|---|---|---|---|---|---|---|---|---|
| none (baseline) | 39.2 | - | - | - | - | - | - | - | 0 of 480 | - |
| LEAN2 #1 | 38.8 | 292.5 / 295.1 / 348.4 | 300 of 300 | 0 | 300/300 | 0 | 0 | 0 | 3639 of 4677 | 33 561 552 |
| LEAN2 #2 | 38.8 | 292.5 / 295.3 / 301.2 | 300 of 300 | 0 | 300/300 | 0 | 0 | 0 | 3636 of 4682 | 33 779 912 |
| LEAN3 #1 | 38.9 | 38.6 / 42.9 / 60.0 | 0 | 0 | 300/300 | 0 | 0 | 0 | 2 of 934 | 31 143 112 |
| LEAN3 #2 | 39.0 | 38.5 / 43.3 / 50.4 | 0 | 0 | 300/300 | 0 | 0 | 0 | 3 of 935 | 31 147 232 |

LEAN2 spends its 250 ms busy wait on every call (each call is +254 ms over OLD, none exceeds the 250 + 100 ms bound by itself, and the concurrent writer is locked out for most of the run: 78 % of its attempts). LEAN3 never waits: no call is more than +21 ms over OLD, and the writer sees 2 to 3 "database is locked" out of about 934 attempts (the baseline without doors is 0 of 480; these few are the door's own INSERT commit windows against a `timeout=0` writer, and I did not separate them further). Rows are written in every call. What this shows about the checkpoint: with a pinned reader the TRUNCATE cannot complete, so LEAN3 skips it and the WAL keeps growing (5.7 MB to about 31 MB over 300 doors, 0.09 MB per door, about 5 times what a door alone leaves because the writer also adds rows); the bound on the WAL size therefore holds only while no reader pins an old snapshot. The latency did not grow with the WAL in this run because a connection is open (as in keeper7 of wave 3). `integrity_check` ok after every run.

### 5c. 441 MB `.backup` copy, LEAN3 (read-only source; copy deleted afterwards)

Fresh `.backup` (446 451 712 bytes, 162 283 rows), 1000 sequential LEAN3 doors in four blocks of 250 alternated with 250-call OLD blocks, load 3 to 11.

| block | LEAN3 median / p90 / max (ms) | OLD median / p90 / max (ms) |
|---|---|---|
| 1 | 38.8 / 41.0 / 87.1 | 38.5 / 41.5 / 43.4 |
| 2 | 38.9 / 41.3 / 59.8 | 38.8 / 42.1 / 48.6 |
| 3 | 38.8 / 41.5 / 56.6 | 38.8 / 42.0 / 44.5 |
| 4 | 38.7 / 41.0 / 58.5 | 38.6 / 41.8 / 44.1 |
| all | 38.8 / 41.2 / 87.1 | 38.7 / 41.9 / 48.6 |

WAL after 100, 250, 500, 1000 doors: 1 899 352, 510 912, 939 392, 1 734 552 bytes; ceiling 4 190 072 (checkpoints at about 230, 460, 690, 920; the largest call, 87 ms, was in the first block; no 200 ms spike in these four). 0 warnings, exit codes 0, rows exact (163 283 = 162 283 + 1000), `integrity_check` ok. Added over OLD: +0.1 ms (limit 10 ms).

### 6c. Lock holder against LEAN3

`lock7d.py` (writer holds `BEGIN IMMEDIATE` for 1 s with 0.1 s gaps, small row per hold) and `lock7e.py` (`writer2.py`: 4.5 MB row replaced in every hold, autocheckpoint off, so a checkpoint is due at almost every call that gets the lock); both start with a 5 388 992-byte WAL (past 4 MiB, pre-filled with 300 LEAN1 doors); 300 LEAN3 doors alternate with 300 OLD calls.

| variant | OLD median / max | LEAN3 median / p90 / max | slowest LEAN3 call vs OLD median + 250 + 100 | rows written / lost / warnings on stderr | exit codes | stdout mismatches vs OLD | WAL resets seen |
|---|---|---|---|---|---|---|---|
| (b) small-row writer | 38.6 / 43.7 | 289.8 / 291.7 / 296.5 | 296.5 ms = OLD + 257.9; bound 388.6 ms: pass | 75 / 225 / 225 | 0 and 0 | 0 | 0 (the pre-filled WAL was merged at the first call; later max 2.97 MB) |
| (c) 4.5 MB-per-hold writer | 38.3 / 49.0 | 289.8 / 291.5 / 296.5 | 296.5 ms = OLD + 258.2; bound 388.3 ms: pass | 75 / 225 / 225 | 0 and 0 | 0 | 74 |

Rows written plus lost equals 300; each lost row printed "the usage record of this call was not written: database is locked: Error code 5: database is locked". Same numbers as LEAN2 in 3b (301.0 and 300.6 ms): the busy_timeout(0) change does not alter this case. `integrity_check` ok after both.

### 7c. Sub-project layout

Scratch git repo `sub7/` with `.codescout/usage.db` at its root (a copy of the small db) and `packages/app/.codescout/project.toml` (`[project] name = "app"`) with its own `usage.db` (a copy of the small db), a `docs/` copy in both, a separate scratch catalog (`XDG_DATA_HOME`). One `codescout call doc '{"action":"find","kind":"bug"}'` per start; rows counted by door pid.

| binary | `--project` | exit code | new rows in the root db | new rows in the sub-project db | `project_root` of the new row |
|---|---|---|---|---|---|
| LEAN3 | `sub7/packages/app` | 0 | 0 | 1 | `sub7/packages/app` |
| LEAN3 | `sub7/packages/app/src/deep` | 0 | 0 | 1 | `sub7/packages/app` |
| LEAN3 | `sub7` (repo root) | 0 | 1 | 0 | `sub7` |
| LEAN2 (for comparison) | `sub7/packages/app` | 0 | 1 | 0 | `sub7` |
| LEAN2 | `sub7/packages/app/src/deep` | 0 | 1 | 0 | `sub7` |
| LEAN2 | `sub7` | 0 | 1 | 0 | `sub7` |

LEAN3 writes into the sub-project's own database (and records the sub-project as `project_root`) and not into the root's; LEAN2 wrote the same call into the repository root's database. `integrity_check` ok on both databases. What this cannot see: whether the server uses the same database for the same project (I did not run a server; the tip's own tests cover the equivalence).

### 8c. Integrity and kill -9

`PRAGMA integrity_check` ok on every scratch database LEAN3 wrote into: the 5000-door small db with its leftover WAL (before and after the server open), the mixed-series db, the four reader-check dbs, the 441 MB copy, both lock-holder dbs, both sub-project dbs. Kill runs with LEAN3 (SIGKILL at a random delay), four runs of 200 doors, `integrity_check` and `quick_check` ok in each:

| run | completed | killed | rows from completed | rows from killed | final row count | = 3343 + completed + killed-with-row |
|---|---|---|---|---|---|---|
| kill8c #1 (100 sequential, half killed at 3 to 45 ms; 100 in batches of 8 with 3 kills each) | 122 | 78 | 122/122 | 4 | 3469 | yes |
| kill8c #2 | 123 | 77 | 123/123 | 3 | 3469 | yes |
| kill8d #1 (200 sequential, every one killed at 30 to 46 ms) | 115 | 85 | 115/115 | 38 | 3496 | yes |
| kill8d #2 | 117 | 83 | 117/117 | 34 | 3494 | yes |

A killed door either wrote its whole row or none; no partial or duplicate row. A process kill only: no power-loss or kernel-crash test (LEAN3 uses `synchronous=OFF` when the WAL is empty at open and NORMAL otherwise); a SIGKILL during the TRUNCATE checkpoint was not targeted and, with one checkpoint per 230 doors, was probably hit rarely if at all.

### Blind spots of wave 3c

- One host and one file system (btrfs on NVMe); load 12 to 35 during the 5000-door series, with one-block disturbances in all arms (blocks 12, 13, 18); a 1 ms difference is not attributable. The large checkpoint-spike mode (200 to 520 ms, about 1 call in 400) is unchanged from 3b and its cause is still not isolated.
- The log-restart header sync of `synchronous=NORMAL` was not isolated; only steady-state NORMAL calls (WAL non-empty at open) and the TRUNCATE-then-empty-WAL case were timed (see 2c).
- The reader check used a python reader and a python writer with `wal_autocheckpoint=0`; the real server's connections, its autocheckpoint and the length of its read transactions were not used. While a reader pins an old snapshot the WAL can grow without bound (31 MB in 300 doors there); I did not test a longer run or what happens when the reader finally ends and a door then has a large WAL to checkpoint.
- The 2 to 3 "database is locked" errors the 20 ms writer saw during the LEAN3 runs were not attributed (door INSERT windows are the likely cause).
- The sub-project check covered one nested layout and one CLI call; whether the server resolves the same database was not run.
- No power-loss or kernel-crash test; kill -9 hit the checkpoint only by chance. The python stand-in is not the real server.

### Cleanup (wave 3c)

The 441 MB copy, `stash7c/`, `stash7m/`, `sub7/` and its catalog, and the control copies were removed; the writer and reader processes ended in their scripts (`ps` shows no writer, hog, dd or fsync process); nothing was written to the live `usage.db` (the `.backup` source was opened `-readonly`); the feature worktree is clean at 64e828d91. Scratch dir total is about 300 MB (binaries 44 MB each).
