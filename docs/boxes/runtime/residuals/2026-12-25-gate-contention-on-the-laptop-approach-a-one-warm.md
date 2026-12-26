---
kind: entry
status: open
title: Pilot one incremental target tree in the next real Rust task on the laptop (approach A of the gate contention brainstorm)
claimed_by: agy:9bb52739-139c-415c-b94d-93334dcc2d2c
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-25 edited:title codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-26 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-25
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
