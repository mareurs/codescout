---
kind: entry
status: done
title: Pilot one incremental target tree in the next real Rust task on the laptop (approach A of the gate contention brainstorm)
claimed_by: agy:9bb52739-139c-415c-b94d-93334dcc2d2c
closed: 2026-12-26
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-25 edited:title codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-26 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 open -> done codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
status_since: 2026-12-26
---

**Goal** (operator, 2026-12-26): less slowdown when sessions work in parallel on the laptop. The operator approved a pilot inside real work, with no build made only for the test.

**Who:** ONE session, the next one with real Rust edits on this laptop. Claim this entry first (`claimed_by`). Two sessions in the same tree would spoil the numbers.

**How:** run your targeted tests with this command, always from the same worktree:
```
time scripts/with-slot.sh env -u CARGO_INCREMENTAL CARGO_TARGET_DIR=$HOME/.cache/codescout-incr-pilot cargo test --lib -- <filter>
```
The lease keeps the two-slot limit and logs the duration in `~/.local/state/codescout/gate-pool.log`. `CARGO_INCREMENTAL` must be unset, not `1`: sccache refuses an explicit value. The command has not been run yet.

**Record here:** the duration of the first (cold) run, of 3 or more runs after a small edit, `uptime` at each, and `du -sh ~/.cache/codescout-incr-pilot` at the end. Then remove that folder.

**Decision rule:** rebuilds after an edit under about 2 min: write a short design for one incremental slot, for the operator to approve. About 4 min: drop approach A. In between: show the operator the numbers.

**Baseline (pool log, 2026-12-19 to 12-26, incremental off, runs of any length):** median 230 s when the previous lease of the slot was the same checkout (n=273), 324 s when it was another one (n=161). So 63% of the leases can use incremental state without a constant path. `gate.sh` took 15.3 h of slot time in 30 runs, targeted runs 65.0 h in 497 (to 12-25).

**Do not switch the pool default for the pilot:** `slot_reset_on_settings_change` (`scripts/slot-pool.sh`) empties a slot when the build settings change, so worktrees with the old and the new script would empty each other's slots.

**Stopped before:** a separate 12-build measurement, on 2026-12-26 at 00:21, with no build complete (rustc for the lib test at 600 s elapsed, 7 min 04 s CPU, 2.1 GB RSS, from an empty tree, incremental off).

**Approach C (checked 2026-12-26, nothing changed by this session):**
- `nice` for builds: dropped, it has no effect between sessions here. Each session, the browser and the other services run in cgroups of their own with equal weight, and `nice` counts only inside one cgroup. Measured with two busy loops on one CPU for 4 s, twice: a normal app against a nice-10 process in another cgroup got 1.97 s and 1.98 s, then 1.96 s and 1.95 s.
- What does work: `systemd-run --user --scope --slice=background.slice` (CPUWeight 30) gave 3.04 s and 0.88 s, then 3.12 s and 0.84 s. Two costs: systemd-run dropped an inherited fd in a test, so it must wrap the script before the slot lease, or the lock is lost; and the build leaves the cgroup of its session, so stopping the session service (KillMode=control-group) no longer ends the build. Not built; the operator has not decided on it.
- Test cap in the sibling project whose Node suites run beside these builds: merged there on 2026-12-26 (5ffb534e): its test script lets one whole suite run at a time on the machine.
- `gate.sh` refusing a branch's own work in a linked worktree: merged on 2026-12-26 (baf5e6b62); `CODESCOUT_GATE_BRANCH=1` runs it anyway.

## Pilot results (2026-12-26, `agy:9bb52739-139c-415c-b94d-93334dcc2d2c`, worktree `.worktrees/box-edit-show`, branch `fix/box-edit-show` merged at `34faeaa2c`)

Command used for every run:
`uptime && time scripts/with-slot.sh env -u CARGO_INCREMENTAL CARGO_TARGET_DIR=$HOME/.cache/codescout-incr-pilot cargo test --lib -- <filter>`

| Run | Scope | `uptime` at start | Slot wait | Cargo `Finished` | Total `real` | `user` / `sys` | Outcome |
|---|---|---|---|---|---|---|---|
| Run 0 (Cold) | Cold tree after Fix 1 (`scratch.rs`) | `03:33:26 ... load: 23.29, 19.85, 20.44` | 140s | ~`15m 50s` | `18m13.974s` | `17m3.99s` / `3m1.40s` | 114 passed (`3.83s`) |
| Run 1a (err) | Multi-file (`hydrate.rs`, `load.rs`, `read.rs`) | `03:59:04 ... load: 13.27, 11.04, 13.05` | 190s | *(test typo)* | `5m2.611s` | `1m26.00s` / `0m23.31s` | exit 101 |
| Run 1 (Incr) | Multi-file (`hydrate.rs`, `load.rs`, `read.rs`) | `04:05:03 ... load: 7.70, 9.10, 11.61` | 190s | ~`3m 08s` | `6m23.342s` | `3m46.39s` / `0m51.11s` | 138 passed (`5.37s`) |
| Run 2a (err) | Single-file leaf (`scratch.rs`) | `04:14:19 ... load: 3.94, 5.57, 8.68` | 570s | *(test assert)* | `10m50.475s` | `0m27.91s` / `0m34.00s` | exit 101 |
| Run 2 (Incr) | Single-file leaf (`scratch.rs`) | `04:29:01 ... load: 2.15, 7.75, 10.20` | 0s | **`1m 43s`** | `1m47.974s` | `2m49.22s` / `0m34.32s` | 115 passed (`3.01s`) |
| Run 3 (Incr) | Single-file leaf (`read.rs` + `read_door`) | `04:32:18 ... load: 6.58, 7.66, 9.73` | 180s | **`1m 48s`** | `5m3.436s` | `2m46.66s` / `0m39.99s` | 140 passed (`5.42s`) |
| Run 4 (Incr) | 5-file Opus fixes (`repo_graph.rs`, `hydrate.rs`, `load.rs`, `read.rs`, `scratch.rs`) | `05:11:39 ... load: 6.15, 5.34, 5.82` | 1180s | **`2m 30s`** | `23m26.912s` | `4m14.37s` / `1m27.55s` | 257 passed (`6.59s`) |
| Run 5 (Incr) | Single-file leaf (`scratch.rs` I5 fix) | `05:40:06 ... load: 14.16, 9.02, 6.37` | 250s | **`1m 26s`** | `6m1.943s` | `2m23.57s` / `0m47.02s` | 116 passed (`4.18s`) |

- **Disk footprint (`du -sh ~/.cache/codescout-incr-pilot`):** `6.6G`–`6.8G` across 6 builds (removed after pilot).
- **Verdict against decision rule:** All 3 single-file leaf rebuilds finished in **`1m 26s` – `1m 48s`** (well under the ~2 min threshold, vs 230 s–324 s non-incremental baseline); 3–5-file core edits took `2m 30s` – `3m 08s`. **Approach A clears the <2 min criterion for typical single-file iterations** and merits a short design for one incremental slot. Note that slot-queue waits (140 s–1180 s) dominated wall time on 6 of 8 runs.

## Reading of the results (2026-12-26, `codescout:d7bb952c`)

- The durations agree with the pool log: single-file runs held the lease 91, 107 and 113 s, runs over 3 to 5 files 157 and 177 s. In the same night another checkout with incremental off took 203 to 242 s in 6 runs. Different edits, so this is an estimate of about half, not a controlled result.
- Most waits of the pilot were not a full pool: from 03:35 on, all but one had the reason "the disk pool is over its budget". The pilot tree itself took 6.8 GB of the free space, so a third tree is the wrong shape.
- Next step: the design in `docs/superpowers/specs/2026-12-26-one-incremental-slot-design.md` (slot 1 of the two becomes incremental) waits for the operator. Nothing is built.

## Closed

The pilot ran and met its rule; the incremental slot is built (285fd4a7e, merged in 91cca1e6d). The check after one week and the background.slice decision have entries of their own.
