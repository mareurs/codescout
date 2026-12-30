---
kind: entry
status: blocked
title: On 2027-01-02, check in the pool log whether the incremental slot 1 of the gate pool pays off, else turn it off
created: 2026-12-26
entry_kind: residual
log:
- '2026-12-26 open created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
revisit_by: 2027-01-02
status_since: 2026-12-28
---

Disk slot 1 is incremental since 91cca1e6d (2026-12-26). Design and numbers before: `docs/superpowers/specs/2026-12-26-one-incremental-slot-design.md`.

**Check, one week after the merge,** in `~/.local/state/codescout/gate-pool.log`: take the `lease` lines of `with-slot.sh` with `slot=1` and no `CARGO_INCREMENTAL`, their `end` lines (`duration_s`, `peak_own_mb`), and keep the commands with `cargo test --lib`.

- Same checkout as the previous lease of slot 1: median under 180 s.
- Another checkout: not more than 10% over the median before, 467 s.
- `peak_own_mb` of slot 1: not measured before the merge; the ceiling of every slot is 15360 since 28a19a782 (incremental state goes first, the whole slot only when still over). Count the `over the 15360M ceiling` cases: a slot emptied by it in normal use means the ceiling is too low.
- Waits with the reason "the disk pool is over its budget": 57 (6.1 h) up to 2026-12-26 at a reservation of 16384 per slot. 28a19a782 made it 12288, at which 54 of them fit. CODESCOUT_GATE_ONE_BUILD=1 (another session's branch) also ends them, so say which one was active.

**Since 2e6d6cece (2026-12-26, about 09:00) one build runs at a time** (CODESCOUT_GATE_ONE_BUILD=1 on this laptop), and runs that overlapped took about twice as long. The medians above come from before it, with overlap. Compare slot 1 with `--lib` runs in slot 0 after that time, or with earlier runs that did not overlap another lease; a pass against 467 s alone does not show that the incremental state is the cause.

**The desktop is a separate case (2026-12-28).** Since ddb72921d the RAM tier has incremental slots too, and there the rebuild after a one-function edit took 37 to 38 s against 132 to 136 s. `CODESCOUT_GATE_INCR_SLOT=off` turns off both, so a failure on the laptop must not make `off` the default for a machine with the RAM tier.

**If one of the first two fails on the laptop:** make `off` the default of `CODESCOUT_GATE_INCR_SLOT` (`scripts/slot-pool.sh`) and show the operator the numbers.

**Another laptop (54 GiB, 2026-12-30), not this check's machine:** slot 1 had another checkout before in each of its 15 leases, so its state served nobody. Since 2615bb588 a machine of 40 to 96 GiB has a tree per checkout. This entry now covers only the machine under 40 GiB, which keeps two slots.

**Not verified at the merge:** no real cargo build ran through the new code, because the operator wants no build made only for a test. `tests/gate-slot.sh` (case AN) covers slot choice, settings, fallback, switch and limit with a stub cargo. The first real `cargo test --lib` empties the old slot 1 and builds cold.
