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
unverified: 'Not established: which slots held the 43.3 GB at the ENOSPC of 2026-11-20 (the pool log, shipped in e006248e0, did not exist then); which lane or command makes a slot grow past a cold full tree (11057 MB measured against 15, 22.5 and 32 GB seen); the free space at lease time of the 2026-11-19 failure; whether another session hit the same ENOSPC. The log has had one real lease (sleep 70, 2026-11-21) and one full gate run; not checked: a lease that ends in an ENOSPC.'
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

### Measured 2026-11-21 (session `22ef6ed8`)

- **Distinct checkouts do not make build variants.** The real `slot_evict_foreign_members` was run over a two-file workspace in four checkout paths and six leases (`a b a c b d`): one test binary, one `libm` rlib and `deps/` at 14148 KB after every lease, with the eviction removing 3 units each time. Cargo hashes a path package relative to the workspace, so a new worktree path does not change the hash. The hypothesis "each lessee leaves a generation" is rejected.
- **The variants come from the lanes of one run.** In `slot-0` the 29 `codescout-*.d` files in `deps/` appear in bursts of seconds (11-20 19:50 and 19:51, 11-21 08:50 and 08:51), not one per checkout. The live fingerprints name the cause: `features=[]` against `default, http, local-embed, remote-embed`, each over `lib`, `bin`, `test-lib` and `test-bin`, and the two profile hashes. The pool log shows 34 distinct `codescout` hashes in `slot-0` at 09:33.
- **A cold full tree is 11057 MB, not 10240.** A private build with the RAM tier's cargo env (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`, `CARGO_INCREMENTAL=0`) at `ba197b338`, lanes as in `gate.sh`: clippy `--features local-embed` 1264 MB, clippy `--no-default-features` 1389 MB, `test --no-run --no-default-features` 6007 MB, `test --no-run` 11057 MB. Doc tests were not built. `COLD_MB` is 10240; the calibration of 2026-11-01 measured 9985 to 10022 MiB.
- **The ENOSPC of 2026-11-20 was the logical limit.** The gate's closing line in `gate-20261120-c.out`: `zram1; 43.3G logical, 13.6G RAM of 20.0G cap, 0.0G free`. The 44 GiB logical size was full while RAM held 13.6 of 20.0 GiB. The ratio is 3.0 to 3.2 (`mm_stat` on 2026-11-21: 29.4 GB logical in 9.35 GB), against the 2.2 that the pool rule assumes. Which slots held the 43.3 GB at that moment was not recorded.
- **One slot grew from 15 to 32 GB in under an hour.** `slot-0` was 15 GiB by `du -sh` at 08:44, 22503 MiB at 09:33 (`evict_scan` and `lease`), and `tree size 32G` in the closing lines of one full `./scripts/gate.sh` at 09:43 (RAM pool total 33G). The first `admit` line says `own_mb=22504 own_need_mb=4096`: the admission test assumes at most 4096 MiB of growth for a warm slot that is already 22.5 GB.

## Hypotheses tried

1. The lease was admitted at `0.0G free`. Rejected: the `0.0G free` line is printed after the run (`scripts/gate.sh:312-318`), and the lease line says the budget was covered.
2. The `.cli_doc-pin-*` links are the bulk. Rejected: 4.4 GiB of 35.
3. Stale workspace-crate outputs are the bulk. Partly: the workspace lib and bin are 7.6 GiB, but the test executables are 17.1 GiB.

## Fix

Instrumentation shipped 2026-11-21 in `e006248e0` (the pool log, see Tests added); the fix itself is not chosen. Options, none designed or measured. Each costs a cold build of about 20 minutes when it empties a warm slot.

- Apply a size ceiling to a kept RAM lease, set below the pool size divided by the slot count, not the disk default.
- Recalibrate `COLD_MB` and `GROWTH_MB` to a full gate run of today.
- Remove the outputs of hashes that have no live fingerprint.
- Check the free space while a run builds, so a short pool fails with its cause named.

## Tests added

For the pool log only, not for the fix: `tests/test_gate_pool_log.py` (27 cases; the lock case was checked red by removing `os.closerange`) and case Y of `tests/gate-slot.sh` (Y1 was red, 15 of 20 short leases left the lock held, until the watcher closed the lock fd in the child; the suite is then 539 passed, 0 failed). No test pins the RAM ceiling. The bug is open. A red test would lease a RAM slot over the RAM ceiling in the fake pools of `tests/gate-slot.sh` and expect it to be emptied.

## Workarounds

`CODESCOUT_GATE_RAM_SLOTS=0 ./scripts/gate.sh` sends the lease to the disk pool. An environment value wins over `gate-pool.env` (`scripts/slot-pool.sh`, comment at line 182). Do not delete another session's slot.

## Resume

Read the pool log after some days of ordinary use: `grep event=end ~/.local/state/codescout/gate-pool.log`, sorted by `growth_mb`, with `new_variants` and `cmd` on the same line, then the `admit` lines before any ENOSPC. That says which lane or command grows a slot and whether the admission test was wrong or the build outgrew it. Then choose among the options under Fix. Two numbers already point the same way and need no log: a cold full tree is 11057 MB against `COLD_MB` 10240, and the logical size of the zram (44 GiB) binds before its RAM cap (20 GiB) at the real ratio of about 3. The second is machine configuration, not repo code.

## References

- `docs/issues/archive/2026-09-24-the-gate-pool-bounds-how-many-trees-not-how-big-each-grows.md` (bug `503fa887ab0ec144`): the disk fix this bug lacks on the RAM path.
- `docs/issues/2026-11-04-gate-disk-slots-have-no-idle-age-bound.md` (bug `e7442516ad9fa057`): its caveat says the ceiling is checked only at lease start.
- `docs/issues/2026-10-30-the-gate-wall-time-is-recorded-nowhere-and-dev-debug-info-makes-huge-test-binaries.md` (bug `e1515917e4215c93`): test binaries of 300 to 582 MB.
- `docs/conventions/gate-ram-tier.md`
