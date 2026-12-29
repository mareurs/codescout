---
kind: entry
status: in-force
title: 'Gate RAM tier: go-live checks and calibration (2026-11-01, this machine "ripper")'
anchors:
- docs/conventions/gate-ram-tier.md sha256:a410e9eae5c71e89a6b188d337a421263b3053385a4e3a983d3248060a3d0144
- src/lib.rs sha256:706183fae65ec7c347262dc8b64a91ad3629910ff7719ab89f47d86a68dd3c44
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/gate-ram-tier-calibration-20261101` on 2026-12-14.**

Rollout done with the user's approval at each sudo step (see docs/conventions/gate-ram-tier.md; branch merged into experiments at d00107d9b, not pushed). zram1 44 GiB logical, 20 GiB RAM cap (`zram-resident-limit`), ext4 `discard,noatime`; pool unit codescout-gate-ram-pool.service; user timer codescout-gate-ram-evict.timer every 10 min; `~/.config/codescout/gate-pool.env` with the 7 defaults; linger on.

## Go-live checks
1. PASS: full `./scripts/gate.sh --check` in a RAM slot (slot-0), all lanes 0, PYTHON_LIGHT=0. Run 1 (cold) TOTAL=1209 s; run 2 (warm, a peer gate building at the same time) TOTAL=1463 s. NOT a disk-vs-RAM speed comparison (different warmth and load).
2. PASS: discard frees RAM. Deleting idle slot-0 under `flock -n`: `df` used fell 20052 -> 9756 MiB at once; zram `mem_used` 6708 -> 5847 MiB right after `sync`, -> 3287 MiB six seconds later (one journal commit). 3.4 GiB of RAM came back.
3. PASS: ratio orig/mem_used = 2.99 to 3.04 (45 samples, very stable), above the 2.2 assumed (the pool rule's x22/10 is hard-coded, conservative by ~36%).
4. PARTIAL: warm growth. Unchanged-source rerun: 0 MiB. Three changed-source rebuilds (one-line edit of src/lib.rs, `cargo test --workspace --no-run`, 144 to 171 s each): slot-0 9985 -> 10297 MiB after the first (+312 MiB), then 0 and 0; transient peak seen by the sampler 10717 MiB (+732 MiB); zram RAM +188 MiB net. NOT measured: a Cargo.lock / dependency change (rebuilds every dependency; stale artifacts stay), so GROWTH_MB=4096 was NOT validated downwards.
5. PASS (not isolating the trigger): `systemctl restart systemd-zram-setup@zram1.service` stopped the pool unit, the mount returned, the pool unit ran again at once, pool dir owned by marius:marius exists, reserve 0. A pass may come from Requires= propagation alone.

## Peaks (sampler every 20 s, two gates building at once: this session's and a peer's in another worktree)
- peak zram mem_used 6.8 GiB of the 20 GiB cap; peak orig 20.8 GiB; two full slots ~ 20 GiB logical in ~6.7 GiB RAM (~3.4 GiB RAM per full slot).
- full slot size 9985 to 10022 MiB vs COLD_MB 10240.
- lowest MemAvailable 37 GiB; MEM_FLOOR_MB 12288 was never near.
- SWAP WAS ALREADY EXHAUSTED before the rollout (zram0 16 GiB full, /swap/swapfile 31.9 of 32 GiB): SwapFree 0 to 22 MiB for the whole measurement, with 77 GiB MemAvailable at the start. The RAM tier holds only ~7 GiB and does not cause it, but a memory spike has no swap to fall back on.

## Recommendation (data-driven, not yet applied)
- Keep GROWTH_MB=4096 until a Cargo.lock change is measured (budget is not the binding constraint: at 6.8 of 20 GiB there is no pressure).
- COLD_MB 10240 is right (full slot ~10.0 GiB).
- RAM cap 20 GiB is a ceiling; actual peak 6.8 GiB. Could be lowered to ~12 GiB if the RAM is wanted elsewhere; not needed.
- MEM_FLOOR_MB: 12288 is far below observed MemAvailable; only matters under a real spike.

Raw data (scratchpad, session d7c41d8c): ram-rollout/samples-final.csv, growth-build-{1,2,3}.log, gate-run2.log.

## Resized on 2026-12-28 (operator approved)
zram1 is 96 GiB logical with a 42 GiB RAM cap; gate-pool.env has `CODESCOUT_GATE_RAM_SLOTS=6` and `CODESCOUT_GATE_RAM_INCR_SLOTS=4` (code: ddb72921d), and `CODESCOUT_GATE_RAM_IDLE_MIN=240` instead of 60, so incremental state outlives a break. Why: from 2026-11-21 to 12-28 the pool log has 3154 RAM skips, 58 for "all slots held" and nearly all others for the pool budget; logical space reached 44024 of 44040 MiB while RAM use peaked at 14241 MiB.
- `cargo test --lib --no-run` after a one-function edit, 3 runs each: 132 to 136 s in a plain RAM slot, 37 to 38 s in an incremental RAM slot, 32 to 33 s in the incremental disk slot. Cold: 166, 190 and 202 s (one run each).
- One incremental `--lib` slot: 6.3 GB logical, compression ratio 2.29, below the 2.99 to 3.04 above and the 2.33 the cap was sized on. A full pool of such slots would reach the RAM cap at about the same time as the logical size.
- `jobs = 64` instead of 24 in `~/.cargo/config.toml` brought nothing: 177.6 against 171.5 s for a cold `cargo test --workspace --no-run` without sccache (one run each, about 5 cores busy on average). Kept at 24.

## On-demand rules on 2026-12-29 (operator approved)
The tier follows `MemAvailable` (rules: `docs/conventions/gate-ram-tier.md`), and the timer runs every 30 s instead of 10 min.
- tmpfs against zram: `--lib` incremental rebuild 32.1 against 37.2 s (disk 32.7; mean of 4), workspace rebuild 158.2 against 156.4 s (disk 159.8; mean of 3). zram held the data in 2.57 times less RAM, so the tier stays on zram.
- `CODESCOUT_GATE_RAM_GROWTH_MB=4096` stays. In the pool log, 48 of 493 `gate.sh` runs that started in a slot of 6 GiB or more grew past their reservation (median growth 446 MiB, p90 2546, max 10686). The 12 GiB floor covers the rest.
- Swap in use on disk is no sign of memory pressure here: it grew by 1 to 3 GiB in 30 s with 48 GiB or more of `MemFree`. A rule on it emptied five idle slots in 13 minutes and was removed the same day. The cause was transparent hugepages on `always`; since 09:58 that day they are `madvise` (`/etc/tmpfiles.d/transparent-hugepages.conf`, numbers in [[runtime/residuals/2026-12-28-on-the-desktop-the-swap-on-disk-grows-by-1-to-3-gib-in-30-s]]).
