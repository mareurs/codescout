---
id: '1a6ad4aa9d098477'
kind: bug
status: open
title: 'BUG: a kept RAM-tier gate lease skips slot_tend, so no size ceiling bounds the slot, and the pool filled to 100% mid-run (the DEFAULT lane died of ENOSPC)'
owners:
- marius
tags:
- cluster/unclassified
opened: 2026-11-19
severity: medium
unverified: 'Not established: what produced the 13 build variants per test crate (only the four live fingerprints of one test, worktree_write_scope, were read; the other 59 are assumed from the uniform count of 13); the free space at the moment of the lease (the gate does not print it); whether another session hit the same ENOSPC; whether the 35G slot was built with CARGO_PROFILE_DEV_DEBUG=line-tables-only (the kept-lease build settings set it only when the caller has not).'
---

# BUG: a kept RAM-tier gate lease skips slot_tend, so no size ceiling bounds the slot, and the pool filled to 100% mid-run

## Summary

`slot_tend` (the size ceiling, the idle-age bound and the pool count bound) runs only on the disk path of `lease_gate_target` (`scripts/slot-pool.sh:657-661`, under `GATE_TIER != ram`). A RAM lease that is kept never reaches it. The RAM tier has two bounds left: the pool budget at lease time (`ram_pool_fits`, which assumes `GROWTH_MB` 4096 for a warm slot and `COLD_MB` 10240 for a cold one) and the evictor, which empties a slot only after `IDLE_MIN` (60) minutes idle. On 2026-11-19 `slot-0` was 35 GiB in `debug/` against a calibration of about 10 GiB. A full `./scripts/gate.sh` filled the 44 GiB pool to 1.5 MiB free, and the DEFAULT lane died with `rustc-LLVM ERROR: IO failure on output stream: No space left on device`.

## Class fit

The bound exists, and `slot_tend` applies it, but only to a lease on the disk path. The RAM path is a second caller that has no size bound. `cluster/unclassified` is used because I keyword-searched the roster and did not walk it. This is not a claim that no class fits.

## Symptom (Effect)

- Run 1 of `./scripts/gate.sh` (2026-11-19, session `1a64c8c2`): `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=101`. The lease line said `tier RAM (zram1): leased ... the pool budget covered`. The DEFAULT lane stopped at compile with `rustc-LLVM ERROR: IO failure on output stream: No space left on device`, so none of its tests ran.
- `df -h /var/cache/codescout-gate-ram` after the run: `/dev/zram1 44G 43G 1.5M 100%`.
- The gate's own closing note says that a "No space left on device" error in a lane means the RAM tier, not the code. A reader who skips that note reads `DEFAULT=101` as a test failure.
- A rerun with `CODESCOUT_GATE_RAM_SLOTS=0` (disk tier) was green on its third try; the disk tree ended at 58G.

## Reproduction

Not reproduced on purpose. State at 2026-11-19 16:30 EET: `~/.config/codescout/gate-pool.env` has `SLOTS=4`, `GROWTH_MB=4096`, `COLD_MB=10240`, `IDLE_MIN=60`. `slot-0` is leased back to back by the sessions of this checkout, so it is never idle for 60 minutes and the evictor (timer every 10 minutes) never empties it.

## Environment

`experiments`, host "ripper", zram1 44 GiB logical with a 20 GiB RAM cap, pool `/var/cache/codescout-gate-ram/pool`, about 9 live sessions in this checkout (`scripts/peer-sessions.sh`).

## Root cause

Read from the code, not reproduced:

- `slot_tend` has one call site, `scripts/slot-pool.sh:660`, inside `if [ "$GATE_TIER" != ram ]`.
- The default ceiling `SLOT_CEILING_MB_DEFAULT` is 49152 MiB (`scripts/slot-pool.sh:51`). The whole RAM pool is 44 GiB logical, so a ceiling of this value could not fire in the RAM tier even if it were applied.
- `ram_pool_fits` runs once, at lease time. Nothing checks the pool while a run builds, and the need for a warm slot is a flat 4096 MiB. The calibration that set `COLD_MB` (`.codescout/memories/research/gate-ram-tier-calibration-20261101.md`) measured a full slot at 9985 to 10022 MiB and a rebuild after a one-line edit at +312 MiB.
- Cargo does not delete the outputs of superseded build hashes. Measured below.

## Evidence

Measured 2026-11-19, `slot-0` of the RAM pool, after the failed run:

| What | Size |
|---|---|
| `debug/` | 35,370 MiB |
| `debug/deps` | 29,822 MiB |
| `slot-1/debug` | 4,998 MiB |
| `.cli_doc-pin-*`: 196 entries, 17 unique inodes | 4,469 MiB |

`debug/deps` by category: integration test executables from `tests/*.rs`, 1,560 files, 17.1 GiB; workspace lib and bin, 193 files, 7.6 GiB; third-party dependencies, 4,232 files, 5.4 GiB. All 60 test crates have exactly 13 hashes each. For one test (`worktree_write_scope`) `.fingerprint` holds only 4 live units: features `[]`, `default+http+remote-embed` and the full set with `local-embed`, over two profile hashes. So 9 of its 13 outputs have no live fingerprint.

The pins are swept by age (6 hours, `tests/cli_doc.rs`) and are not the bulk.

## Hypotheses tried

1. The lease was admitted at `0.0G free`. Rejected: the `0.0G free` line is printed after the run (`scripts/gate.sh:312-318`), and the lease line says the budget was covered.
2. The `.cli_doc-pin-*` links are the bulk. Rejected: 4.4 GiB of 35.
3. Stale workspace-crate outputs are the bulk. Partly: the workspace lib and bin are 7.6 GiB, but the test executables are 17.1 GiB.

## Fix

Not started. Options, none designed or measured. Each costs a cold build of about 20 minutes when it empties a warm slot.

- Apply a size ceiling to a kept RAM lease, set below the pool size divided by the slot count, not the disk default.
- Recalibrate `COLD_MB` and `GROWTH_MB` to a full gate run of today.
- Remove the outputs of hashes that have no live fingerprint.
- Check the free space while a run builds, so a short pool fails with its cause named.

## Tests added

None. The bug is open. A red test would lease a RAM slot over the RAM ceiling in the fake pools of `tests/gate-slot.sh` and expect it to be emptied.

## Workarounds

`CODESCOUT_GATE_RAM_SLOTS=0 ./scripts/gate.sh` sends the lease to the disk pool. An environment value wins over `gate-pool.env` (`scripts/slot-pool.sh`, comment at line 182). Do not delete another session's slot.

## Resume

First read `tests/gate-slot.sh` for the RAM cases and decide where the RAM ceiling lives. Then read the `.fingerprint` units of the other 59 test crates to confirm the 13-versus-live gap, and find what made the 13 variants.

## References

- `docs/issues/archive/2026-09-24-the-gate-pool-bounds-how-many-trees-not-how-big-each-grows.md` (bug `503fa887ab0ec144`): the disk fix this bug lacks on the RAM path.
- `docs/issues/2026-11-04-gate-disk-slots-have-no-idle-age-bound.md` (bug `e7442516ad9fa057`): its caveat says the ceiling is checked only at lease start.
- `docs/issues/2026-10-30-the-gate-wall-time-is-recorded-nowhere-and-dev-debug-info-makes-huge-test-binaries.md` (bug `e1515917e4215c93`): test binaries of 300 to 582 MB.
- `docs/conventions/gate-ram-tier.md`
