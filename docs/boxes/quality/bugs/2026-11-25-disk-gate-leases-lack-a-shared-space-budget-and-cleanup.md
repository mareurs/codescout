---
kind: entry
status: fixed
title: Disk gate leases lack a shared space budget and cleanup under pressure
anchors:
- scripts/slot-pool.sh#lease_gate_target sha256:52fed62adbcdcc4498fb3a9dd7b07e223663b3a45a159cbb44dfa2c59c11fe40
- scripts/slot-pool.sh#slot_tend sha256:64e1a079ed77bf66856fa2b0d410cb5886fa559283ea13295d34bac510cd920b
closed: 2026-11-28
created: 2026-11-25
entry_kind: bug
last_observed: 2026-11-25
log:
- '2026-11-25 open created codescout:anonymous'
- '2026-11-25 edited:unverified codescout:cfeaf372-e775-42c9-b3a4-8570ae02097f'
- '2026-11-26 open -> landed codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-11-28 landed -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
related:
- e7442516ad9fa057
- '503fa887ab0ec144'
- '1a6ad4aa9d098477'
- db0811b084ccb409
severity: high
status_since: 2026-11-28
unverified: The rule has not run on a real disk under concurrent builds; the defaults (128 GiB budget, 32 GiB per cold build) come from a replay of gate-pool.log, with logical sizes.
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

### Measurements of 2026-11-26 (HEAD a02c71c6c, replay of gate-pool.log)

Source: `~/.local/state/codescout/gate-pool.log`, disk-tier events from 2026-11-21 10:32 to 2026-11-26 00:33 EET: 1463 leases, 1459 with an `end` record, 4 without one (old starts, excluded). Sizes are logical (`own_mb`, from `du`), not Btrfs physical. Scripts: `files/2026-11-25-disk-gate-leases-lack-a-shared-space-budget-and-cleanup/growth.py`, `overlap.py`, `pooltotal.py`.

- **Growth per lease.** Cold lease (start under 1 GiB), n=126: median 2.8 GiB, p90 26.5 GiB, max 31.8 GiB. Warm lease, n=1337: median 5 MiB, p90 2.7 GiB, max 29.4 GiB. The eight largest growths are all 28–33 GiB. A warm lease can still grow almost 30 GiB (25 Nov 20:18: 3.4 to 33.5 GiB; 22:54: 21.8 to 51.3 GiB).
- **Overlap.** 975 of 1459 leases (67%) started while another disk lease ran; the maximum was 6. 107 leases started with at least one other cold lease running; 4 cold leases ran together 3 times.
- **Lowest free space inside a lease.** 74.9 GiB on 22 Nov 23:45, the `d0fac1310` incident. The 25 Nov incident never went below 331.9 GiB.
- **Free-space floor does not cover 25 Nov.** Refusing at lease start when `free0 - reserve(active) - reserve(new) < H` (reserve 32 GiB cold, 3 GiB warm) refuses 15, 67, 142 and 361 leases at H=30, 50, 75, 100 GiB, all on 21–22 Nov. No H up to 100 GiB refuses anything on 23–26 Nov.
- **Pool total.** Reconstructed from the latest size of each slot seen in the last 6 h. Daily peaks (GiB): 21 Nov 143.9, 22 Nov 209.3, 23 Nov 160.7, 24 Nov 77.1, 25 Nov 115.8. On 25 Nov the pool grew from 26 GiB (20:12) to 99 GiB (20:46).
- **Held slots.** From 20:29:52 to 20:35:39 on 25 Nov, slots 0 to 3 were all held by leases with a closed interval. `slot_tend` removes only a slot whose `flock -n` succeeds, so reclaiming idle slots could not bound growth in that window. Only admission control (wait or refuse a new cold lease) could.
- **Pool cap, refusals before any reclaim.** `pool_before + own + reserve > C` for C=64, 96, 128, 160 GiB: 1230, 847, 321, 72 of 1463; on 25 Nov: 49, 21, 0, 0. Read the counts as how often a reclaim would start, not as blocked leases: a warm lease on an existing slot adds no space but is charged 3 GiB.
- **RAM tier.** All 12 `low_free` events are `tier=ram` (`free_mb` 0 to 1893): the zram pool empties, which is why leases spill to the SSD pool. Not measured further here.

Limits. Slot removals are not logged, so the 22 Nov peak (209 GiB) may be too high; `d0fac1310` records 129 GiB for three slots. The flat 32 GiB reserve overstates a cold build that stops early. Peak and minimum values depend on the sample interval. Logical size was 115.8 GiB against 90 GiB physical (`compsize`) on 25 Nov 20:44.

## Fix

Partly implemented in `b5a4df53b` (what it covers and what it leaves is under Resume). Plan as filed: make disk-tier admission and cleanup respect actual filesystem headroom across concurrent gates and with-slot users. Under pressure, reclaim eligible idle slots, including recently used retained slots when necessary. Acquire and recheck each slot's lease before cleanup. Account for concurrent build growth when admitting a new disk lease, and remeasure filesystem availability after reclaim because Btrfs can share blocks. If the safety margin still does not fit, wait or fail with a diagnostic before starting a cold build. Give burst spill slots a reclaim path when the run releases its lease, including the final build of a batch. Preserve normal warm reuse when headroom allows it and maintain the named-slot contract. Pick the default budget and headroom policy from measured cold and warm growth rather than from this host's single incident.

## Tests added

Filing only. Add isolated regression cases to `tests/gate-slot.sh` for low headroom with retained idle slots, overlapping admissions against a shared budget, held-slot preservation, overflow cleanup after the last release, and a clear refusal when all reclaimable space is insufficient. Verify that RAM admission and existing disk behavior under ample headroom still work. Measure actual reclaim on a disposable filesystem fixture or use controlled filesystem readings.

## Related reports

- [Disk-slot idle retention](../../../issues/2026-11-04-gate-disk-slots-have-no-idle-age-bound.md) (`e7442516ad9fa057`, fixed). Commit `d0fac1310` later reduced the default to six hours.
- [Per-slot size ceiling](../../../issues/archive/2026-09-24-the-gate-pool-bounds-how-many-trees-not-how-big-each-grows.md) (`503fa887ab0ec144`, fixed).
- [RAM pool overflow](../../../issues/2026-11-19-a-kept-ram-gate-lease-skips-slot-tend-so-no-size-ceiling-bounds-the-slot-and-the-pool-filled-mid-run.md) (`1a6ad4aa9d098477`, mitigated).
- Related host-level report `db0811b084ccb409` covers reclaim ownership across several classes of experiment artifacts.

## Resume

Done in `b5a4df53b` (2026-11-26): `disk_budget_admit` in `scripts/slot-pool.sh`, called from the disk branch of `lease_gate_target` for an unnamed lease. Rule, in MiB: committed = every slot size + for each held slot (the new lease included) max(0, COLD - size); admitted when committed <= `CODESCOUT_GATE_DISK_BUDGET_MB` (default 131072); COLD is `CODESCOUT_GATE_DISK_COLD_MB` (default 32768). Over budget, free slots other than the new one are emptied largest first, each under its own lock, whatever their age; a pool that still does not fit exits 2, runs nothing and keeps no lock. A named slot is never budgeted; BUDGET=0 turns the rule off; a setting that is not a whole number exits 2. The defaults come from the replay above (a cold build grows 28 to 33 GiB; 4 cold leases ran together 3 times), not from a live run.

Tests: case AC of `tests/gate-slot.sh`, 12 assertions RED before the code, then 659 passed 0 failed. Mutation probe (`scripts/mutation-probe.sh`, five mutations, all killed): held slots owe nothing (3 fail, AC2), a warm slot charged a full cold build (2, AC5), nothing reclaimed (1, AC3), BUDGET=0 not off (2, AC6), a named slot budgeted (1, AC4). `scripts/gate.sh` was not run, on the operator's instruction.

Re-run on HEAD a29fbc78a (2026-11-26): `bash tests/gate-slot.sh` gave 659 passed, 0 failed. No real disk under pressure, and no mutation probe, was run in that re-run.

Not done, each one still open:
- A burst slot gets no reclaim when its lease ends. Only the next lease frees space.
- No wait: a refused lease exits 2 and the caller retries.
- No floor on `df` free space. The replay shows a floor would have acted only on 21 and 22 Nov (disk at 96%), never on 25 Nov.
- Largest-first reclaim order is not pinned by a test: every AC case has one candidate.
- Nothing was run on a real disk under pressure. Read `disk_refused` events in `gate-pool.log` and `df` during the next build wave, and tune the two defaults from them.

## Closed

b5a4df53b added disk_budget_admit (scripts/slot-pool.sh:727, called from lease_gate_target at :858): a shared pool budget with largest-first reclaim and refusal; tests/gate-slot.sh AC0-AC7 cover it. Residual gaps are filed as 2026-11-26-disk-gate-budget-leaves-four-gaps-no-burst-reclaim-at.
