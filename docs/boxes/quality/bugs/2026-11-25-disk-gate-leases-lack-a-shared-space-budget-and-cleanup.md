---
kind: entry
status: open
title: Disk gate leases lack a shared space budget and cleanup under pressure
anchors:
- scripts/slot-pool.sh#lease_gate_target sha256:52fed62adbcdcc4498fb3a9dd7b07e223663b3a45a159cbb44dfa2c59c11fe40
- scripts/slot-pool.sh#slot_tend sha256:64e1a079ed77bf66856fa2b0d410cb5886fa559283ea13295d34bac510cd920b
created: 2026-11-25
entry_kind: bug
last_observed: 2026-11-25
log:
- '2026-11-25 open created codescout:anonymous'
related:
- e7442516ad9fa057
- '503fa887ab0ec144'
- '1a6ad4aa9d098477'
- db0811b084ccb409
severity: high
status_since: 2026-11-25
---

## Summary

Concurrent CodeScout gates can fall back from the RAM pool to the SSD pool and consume tens of GiB before disk cleanup can help. The disk path admits concurrent leases without checking filesystem headroom or reserving space for the builds already admitted. Its cleanup policy uses one slot's size, slot number and idle age. On 24–25 November 2026 on ripper, two waves of Cargo builds coincided with a drop from 446.89 GiB to a measured low of 331.92 GiB free on the root Btrfs filesystem.

## Symptom

Pending gate jobs filled several disk-backed Cargo target directories at once. On 25 November the root filesystem lost 72.39 GiB in 32 minutes. The temporary fourth slot completed normally, then a subsequent disk lease coincided with 36.76 GiB of free space returning in the next two-minute sample. People watching `df` see roughly 100 GiB disappear between the previous morning and the evening peak even though several caches are temporary. The run reached 331.92 GiB free in this incident. A separate, earlier low-headroom incident on 22 November is recorded in commit `d0fac1310` (129G of disk slots, 76G free), before the idle retention default was shortened.

## Reproduction

Observed on 24–25 November 2026 on ripper, root and home on the same Btrfs filesystem and a separate zram gate pool. The completed slot-3 gate ran from `get-guide-box-first-20261125`, HEAD `cca12e43eeb73cf7c7cdfbc07c6a265a10412c33`. The allocator was read on `experiments` HEAD `aeed6ebeb127` on 25 November.

1. With the RAM tier configured, have several worktrees hold RAM slots so another run fails the aggregate RAM admission check. Start concurrent `scripts/gate.sh` and `scripts/with-slot.sh` jobs with on-disk capacity for the test.
2. Observe new disk leases with `CARGO_TARGET_DIR=~/.cache/codescout-gate/slot-N` while older slots are held. Follow disk `lease`, `sample` and `end` records in `~/.local/state/codescout/gate-pool.log`. Compare their timestamps with `/var/log/disk-growth.jsonl` and `df -h /`.
3. For a regression test, model the lease and disk-pressure inputs in the isolated fake pools of `tests/gate-slot.sh`. Use injected free-space readings and locks to exercise overlap at low headroom without filling a real filesystem.

## Root cause

- `scripts/slot-pool.sh#lease_gate_target` (lines 736–813 at `aeed6ebeb127`) checks RAM budget and tries to make room. When RAM admission fails, the disk branch calls `slot_lease` without its optional maximum argument, then `slot_tend` and `lease_evict_lessee`. That branch does not read filesystem free space or reserve growth capacity across concurrent disk leases.
- `scripts/slot-pool.sh#slot_tend` (lines 157–219) checks the leased tree at the start against `CODESCOUT_SLOT_CEILING_MB` (48 GiB by default). It also tries to reclaim unlocked trees at or above `CODESCOUT_GATE_POOL_KEEP` (default 3), or past the idle threshold (360 minutes by default). A held excess slot can finish growing. A recently used retained slot is kept even if the filesystem is under pressure. Reclamation is driven by disk lease entry.
- `scripts/gate.sh` (lines 366–373) reports tree and pool sizes after the build. Neither the per-tree check at admission nor the closing report bounds aggregate disk growth during parallel gate and with-slot runs.

## Evidence

Root filesystem availability from `/var/log/disk-growth.jsonl` (EET, GiB).

| Timestamp | Available | Observation |
| --- | ---: | --- |
| Nov 24 09:14:10 | 446.89 | Local high-water mark |
| Nov 24 10:36:21 | 408.24 | Gate and Cargo writers active during morning build wave |
| Nov 24 23:58:06 | 401.77 | End of first day |
| Nov 25 20:11:40 | 405.62 | Before the main evening wave |
| Nov 25 20:43:50 | 333.23 | Down 72.39 GiB from 20:11:40 |
| Nov 25 20:45:50 | 331.92 | Lowest sampled point in the evening wave |
| Nov 25 20:47:50 | 368.68 | Up 36.76 GiB from the prior sample |

Disk slot telemetry from `~/.local/state/codescout/gate-pool.log` (MiB per tree, measured at the listed times).

| Slot | Before or cold lease | Later sample or close |
| --- | --- | --- |
| Nov 24 slot-1 | 09:32:13, 0 MiB | 10:37:44, 30,921 MiB |
| Nov 24 slot-2 | 10:08:24, 0 MiB | 10:35:34, 4,710 MiB |
| Nov 25 slot-0 | 20:11:13, 26,573 MiB | 20:41:46, 44,762 MiB |
| Nov 25 slot-1 | 20:13:16, 0 MiB | 20:37:00, 34,344 MiB |
| Nov 25 slot-2 | 20:26:23, 0 MiB | 20:33:58, 7,638 MiB |
| Nov 25 slot-3 | 20:29:52, 0 MiB | 20:45:39, 31,791 MiB at completed gate end |

- At 20:13 the RAM fallback diagnostic said **9,754 MiB free versus 18,431 MiB needed** in logical zram capacity, with 3 RAM slots counted in the budget check. It assigned `~/.cache/codescout-gate/slot-1`. During that wave, `/proc` sampling identified `rustc` writing into the disk pool and later captured `cargo-nextest` with `CARGO_TARGET_DIR` in SSD `slot-3`.
- At about 20:44, `compsize -b` on slots 0–3 reported 96,670,131,957 bytes (90.0 GiB) of distinct physical extents after Btrfs compression. The separate slot-0 scan reported 36,270,492,712 bytes. The difference is 60,399,639,245 bytes (56.25 GiB) of additional extents referenced by the new slots within the measured pool. Extents may also be shared outside the pool.
- After the gate in slot-3 ended at 20:45:39, a disk `with-slot.sh` lease at 20:46:16 reported slot-0 at 25,490 MiB. Later inspection found slot-3 absent, slot-0 around 30 GiB by `du`, and the current pool at about 55 GiB physically by `compsize`. That timing is consistent with slot-3 reclaim and slot-0 trimming at the new lease. The exact bytes freed by each removal were not logged.
- The prior morning shows a new slot growing to about 30 GiB by the time the filesystem was down roughly 39 GiB. The historical logs support timing and per-slot growth. Exact Btrfs physical attribution for the first wave, and attribution of every byte of the overall change, remain unmeasured. Per-process I/O in the filesystem logger reports writes and can count repeated writes or overlapping attribution.
- Snapper showed zero retained snapshots for the root and home configs during inspection. The later, separately archived old EP11 scratch directory was created on 11 November. Its removal was after 22:12 on 25 November, over an hour after the gate-pool rebound.

## Fix

Open for implementation. Make disk-tier admission and cleanup respect actual filesystem headroom across concurrent gates and with-slot users. Under pressure, reclaim eligible idle slots, including recently used retained slots when necessary. Acquire and recheck each slot's lease before cleanup. Account for concurrent build growth when admitting a new disk lease, and remeasure filesystem availability after reclaim because Btrfs can share blocks. If the safety margin still does not fit, wait or fail with a diagnostic before starting a cold build. Give burst spill slots a reclaim path when the run releases its lease, including the final build of a batch. Preserve normal warm reuse when headroom allows it and maintain the named-slot contract. Pick the default budget and headroom policy from measured cold and warm growth rather than from this host's single incident.

## Tests added

Filing only. Add isolated regression cases to `tests/gate-slot.sh` for low headroom with retained idle slots, overlapping admissions against a shared budget, held-slot preservation, overflow cleanup after the last release, and a clear refusal when all reclaimable space is insufficient. Verify that RAM admission and existing disk behavior under ample headroom still work. Measure actual reclaim on a disposable filesystem fixture or use controlled filesystem readings.

## Related reports

- [Disk-slot idle retention](../../../issues/2026-11-04-gate-disk-slots-have-no-idle-age-bound.md) (`e7442516ad9fa057`, fixed). Commit `d0fac1310` later reduced the default to six hours.
- [Per-slot size ceiling](../../../issues/archive/2026-09-24-the-gate-pool-bounds-how-many-trees-not-how-big-each-grows.md) (`503fa887ab0ec144`, fixed).
- [RAM pool overflow](../../../issues/2026-11-19-a-kept-ram-gate-lease-skips-slot-tend-so-no-size-ceiling-bounds-the-slot-and-the-pool-filled-mid-run.md) (`1a6ad4aa9d098477`, mitigated).
- Related host-level report `db0811b084ccb409` covers reclaim ownership across several classes of experiment artifacts.

## Resume

Replay the above windows from the pool log to calibrate a disk-tier policy, then implement and test it at the shared disk lease boundary in `scripts/slot-pool.sh`. Record both real free-space readings and per-slot sizes in follow-up verification.
