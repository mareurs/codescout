---
anchors:
- scripts/slot-pool.sh#lease_gate_target sha256:a8a34288baaa77d7e7e835a3eeb08114a55019cfa26ad4122701b546ba21246f
- scripts/slot-pool.sh#slot_drop_incremental sha256:af08be99c1cbf350761eccce9983891e6219ff5d64384a25326ad02e125f23bf
- scripts/slot-pool.sh#disk_budget_admit sha256:9a57cf4f1fcd06571e1de362a7b734532a609d975d597536ec2623f360b84b65
---

# One incremental slot in the gate pool: design

Status: approved 2026-12-26 and built the same day; the one-week check is open. Size: small (`scripts/slot-pool.sh`, `scripts/with-slot.sh`, `tests/gate-slot.sh`).

## Intent

Parallel sessions on the laptop wait for a build slot, and most of the slot time goes to `cargo test --lib` after a small edit, which compiles the whole `codescout` crate again. Shorter runs also shorten the queue. The operator accepts a small risk for that.

**Goals:** a rebuild after a small edit in about 2 min; no third tree on disk; one switch that turns it off.

**Not goals:** a smaller gate; more than two slots; a constant build path (see Later).

## What was measured

| | Runs | Duration of the lease |
|---|---|---|
| Pilot, incremental, one file edited | 3 | 91, 107, 113 s |
| Pilot, incremental, 3 to 5 files edited | 2 | 157, 177 s |
| Same night, incremental off, one checkout (`review-reindent`) | 6 | 203 to 242 s |

The second and third groups are different edits by different sessions, so "about half" is an estimate, not a controlled result. Pilot table: [[2026-12-25-gate-contention-on-the-laptop-approach-a-one-warm]].

Pool log, 2026-12-19 to 12-26: `cargo test --lib` took 44.8 h of slot time in 286 runs; `gate.sh` 16.2 h, clippy 9.3 h, the rest 18.5 h. If all `--lib` runs had used one slot in the order they came, 151 of the 286 (23.7 h) would have followed a run of the same checkout, which is when incremental state is of use. Half of 23.7 h is about 12 h of slot time a week. The other 135 runs gain nothing.

## Approaches

| | For | Against |
|---|---|---|
| **1. Slot 1 of the two is incremental, and `--lib` runs prefer it (proposed)** | no new tree; the settings of a slot never change, so no slot is emptied for it | slot 1 grows more than slot 0 |
| 2. A third, incremental tree | the pool code stays as it is | 6.8 GB more on a disk where free space already blocks the second slot (below) |
| 3. Incremental in both slots | no routing | both slots grow; slots with incremental state and full debug info held 29 to 31 GB, and the disk has 32 GB free |

## Design

1. **The setting belongs to the slot number.** A lease that ends in disk slot 1 leaves `CARGO_INCREMENTAL` unset (sccache refuses an explicit value); slot 0 keeps `CARGO_INCREMENTAL=0`. `line-tables-only` stays in both. A value that the caller set still wins. `CODESCOUT_GATE_INCR_SLOT=off` gives today's behaviour.
2. **Preference, not reservation.** `with-slot.sh cargo test --lib …` tries slot 1, then slot 0. Every other command, `gate.sh` included, tries 0, then 1. No run waits while a slot is free.
3. **A change of checkout stays as it is:** `slot_drop_incremental` removes the state, as [[2026-11-23-a-lease-of-a-gate-slot-removes-the-test-pins-and-a-plain]] decided. No ADR changes.
4. **A size limit.** When a slot is over the ceiling at a lease (`CODESCOUT_SLOT_CEILING_MB`, default 15 GB), its `incremental` directories are removed first, and the whole slot only when it is still over. Slot 1 has no limit of its own.
5. **Tests** go in `tests/gate-slot.sh` with a stub command: order of slots for both kinds of command, the exported setting per slot, the fallback, the off switch, the size limit. They need no cargo build.

## Risks

- **Old scripts.** A worktree with the old `slot-pool.sh` sees other build settings in slot 1 and empties it, and the next run builds cold (about 16 min in the pilot). Merge when few worktrees are open, and tell the open ones to take `experiments`.
- **Disk.** Under about 27 GB free, `disk_budget_admit` empties free slots, slot 1 included.
- **Not measured:** the size of slot 1 when clippy or the gate falls back into it, and a run after a change of checkout with incremental on, which must also write new state.

## Done when

One week after the merge, from the pool log: `--lib` runs in slot 1 that follow the same checkout have a median under 180 s, and those after a change of checkout are not more than 10% slower than before (median 467 s). If either fails, set the switch to off and show the numbers.

## Beside this design: the disk already limits the pool to one slot

Since 2026-12-24, 56 of 81 slot waits (6.0 h of 10.4 h) had the reason "the disk pool is over its budget", not "all 2 slots are held". With both slots near 9.5 GB, the second lease needs about 34.2 GB free (20 GB floor, plus the growth to 16 GB that each held slot could still need); the disk had 32.4 GB free on 2026-12-26 at 05:49. The pilot's own tree (6.8 GB) made this worse while it existed.

Freeing about 2 GB brings the second slot back. Lowering `CODESCOUT_GATE_DISK_COLD_MB` from 16384 to 14336 would too (the largest slot in 414 runs since 12-21 was 13935 MB). The operator asked for a lower limit and not for freed disk, which fills again (2026-12-26): the default is 12288 now, and 54 of the 57 waits for the disk budget in the pool log fit at it (16 at 15360). A second slot may still bring little: runs that overlapped took about twice as long as runs alone (7.6 against 3.8 min median, load not controlled).

## Later

If the week shows that changes of checkout are the main loss, the constant path of `scripts/in-canon-ns.sh` would let every checkout reuse the state. It is opt-in by ADR, so it needs a decision of its own.
