# Task 4 Step 1: cost of the door's usage row (`codescout call doc`)

Date: 2026-11-19. Branch worktree: `.worktrees/door-usage-20261118` at `bc3f4dc90`. Nothing committed, nothing filed, no repository file edited.

## Verdict

**R7 FAILS.** The new median is above the old one by 33.3 ms (series 1) and 194.8 ms (series 2); the limit is 15 ms. Stopped as instructed: nothing was tuned.
A control arm (below) shows the whole difference comes from the usage row write: the new binary with no `usage.db` is as fast as the old binary.

## Setup

- New binary: `scripts/with-slot.sh cargo build --release --bin codescout`, finished in 2m01s, leased target `/home/marius/.cache/codescout-gate/slot-2` (slot may be re-leased). Copied to `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2/scratchpad/door-cost/bin/new-codescout` (44 626 880 bytes, release, default features).
- Old binary: `/home/marius/.cache/codescout/self-bin/df0e72e5e42bba4c8b2b339836bb844e/codescout` -> `/home/marius/work/claude/codescout/target/release/codescout` (46 907 456 bytes, mtime 2026-11-19 08:55; not rebuilt or replaced). Pre-change confirmed behaviourally: one call against the scratch project with an empty 0-byte `usage.db` left the file at 0 bytes and with no `tool_calls` table (zero rows). The new binary, same project, wrote `call:doc|success|1` on its first call into an empty file (it creates the schema).
- Scratch project (`.../scratchpad/door-cost/proj/`), the result is valid for this size only:
  - `docs/boxes/knowledge/horizon/`: copied from the worktree, 15 markdown files, 80 KB (a `readme.md` collection and 14 entries).
  - `.git` (empty `git init`, no commits), `.codescout/usage.db`, and files the binaries created themselves (`.gitignore`, `.codescout/` lock/provenance files, `memories/`, `private-memories/`).
  - No `.codescout/project.toml`, `librarian.toml` or `key-space.toml` were needed.
  - The key `[[knowledge-horizon]]` only resolves through a catalog. `codescout call` cannot reindex, so I ran the MCP server briefly (`codescout start`, one `librarian reindex` call, script `door-cost/reindex.py`) with an ISOLATED catalog: `XDG_DATA_HOME=<scratch>/xdg` (catalog `xdg/librarian/catalog.db`, 15 artifacts, 38 chunks embedded) and `CODESCOUT_ALLOW_TEMP_WORKSPACE=1` (the shared catalog refuses temp-dir roots). Every measured call used the same two env vars. The real shared catalog `~/.local/share/librarian/catalog.db` was not written. That MCP run wrote 2 `librarian` rows into the scratch `usage.db`; I reset the file before measuring.
  - Between series I emptied the table (`delete from tool_calls; pragma wal_checkpoint(truncate)`) so each series shows `call:doc|success|10`. The schema existed from the start of every series, so schema creation is not in the numbers.
  - Each call returns the 4 KB readme record of `[[knowledge-horizon]]`, exit 0 (checked, the script also checks stdout size).
- Measurement: `door-cost/bench.py` (python3 `-I`, `time.perf_counter` around `subprocess.run` of `<bin> call doc '{"action":"get","id":"[[knowledge-horizon]]"}' --project <scratch>`, stdout to a pipe, stderr dropped), alternating old, new, old, new..., no warm-up call, nothing discarded. All 60 calls exited 0.

## Raw numbers (ms)

Series 1 (old / new, in call order):
- old: 60.0, 34.9, 35.9, 41.6, 44.5, 52.0, 61.0, 65.6, 91.2, 67.8 -> median 56.0, mean 55.5
- new: 98.5, 76.7, 77.5, 87.2, 91.4, 82.5, 220.5, 124.6, 113.6, 87.0 -> median 89.3, mean 106.0
- difference of medians: +33.3 ms. Row check: `call:doc|success|10`.

Series 2:
- old: 80.7, 35.0, 34.8, 51.5, 91.4, 139.2, 84.4, 70.6, 42.7, 39.4 -> median 61.05, mean 67.0
- new: 153.4, 130.2, 148.3, 463.9, 277.8, 300.8, 175.1, 312.8, 480.1, 233.9 -> median 255.85, mean 267.6
- difference of medians: +194.8 ms. Row check: `call:doc|success|10`.

Control series 3 (diagnostic, not part of the brief; `door-cost/control.py`, three arms interleaved per iteration: old, new with `usage.db`, new with `usage.db` renamed away for that one call):
- old: 74.1, 64.1, 84.0, 88.8, 74.2, 67.1, 76.9, 77.8, 79.5, 67.0 -> median 75.55
- new with db: 108.4, 101.5, 109.3, 106.1, 193.2, 154.2, 174.1, 164.5, 147.4, 161.7 -> median 150.8
- new without db: 68.3, 64.0, 66.5, 89.1, 70.4, 82.8, 73.6, 73.2, 80.0, 87.1 -> median 73.4
- new-with-db minus old: +75.3 ms; new-with-db minus new-without-db: +77.4 ms; new-without-db minus old: -2.2 ms. Row check: `call:doc|success|10`.

Machine state: load average 62 to 67 on 64 cores during series 2 and the control (other sessions building and testing), so absolute times are inflated and the spread between series is large (series 2 is much slower than series 1 for the new arm). The direction is the same in all three series and in every pair of series 1; in series 2 the lowest new value (130.2) is above the old median. The size of the gap is not reliable; the sign and the cause (the write) are.

One more signal: the scratch `.codescout/usage-lock-holds.log` got one line, `insert 287 ms call:doc`, i.e. one insert held the usage lock for 287 ms (the threshold for that log is not checked here). That is under the load above.

## What the measurement cannot see

- One host, loaded (load average about 60 of 64) during the second series and the control; the 15 ms budget is tighter than the noise, but the effect found is 5 to 15 times larger.
- Warm file cache: both binaries and the catalog were in the page cache; a cold disk would cost both arms more.
- Scratch project is small: 15 files, 80 KB, an isolated catalog with 15 artifacts. The real repository's catalog and tracker tree are far larger, so the read part is cheaper here than in real use. The added cost is the write part only.
- The scratch `usage.db` has at most 10 rows and a freshly truncated WAL. The real `/home/marius/work/claude/codescout/.codescout/usage.db` is 439 MB (seen with `ls`, not opened) and is written by live sessions at the same time, so a real open, WAL and lock wait could cost more per call than here. I did not measure against a copy of it.
- The old and new binaries differ by more than this branch if `experiments` moved between their builds. The control arm (new binary with the db hidden is level with the old one, -2.2 ms) argues against a binary difference, but it is one series of ten.
- Eight-at-once door processes, slow disks and a tmpfs vs real-disk difference are not covered (the scratch lives on the home file system).
- Wall-clock of a full process, not the in-process time of the write; the report does not say which part of the write (open, schema check, lock, insert, commit, fsync) is slow.

## Files

- Report: this file.
- Scripts and raw output: `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2/scratchpad/door-cost/` (`bench.py`, `control.py`, `reindex.py`, `series1.json`, `series2.json`, `control.json`).
