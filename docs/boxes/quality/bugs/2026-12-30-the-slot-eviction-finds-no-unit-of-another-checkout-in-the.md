---
kind: entry
status: fixed
title: The slot eviction finds no unit of another checkout in the target layout of cargo 1.101
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:114124ef-892b-42e3-9fc2-3cc571b3d63d'
- '2026-12-30 open -> fixed codescout:114124ef-892b-42e3-9fc2-3cc571b3d63d'
severity: med
status_since: 2026-12-30
---

**Symptom:** in a tree that cargo 1.101.0 built, a lease that changes checkout evicted nothing, and the second checkout ran the binary of the first (`tests/gate-slot.sh` cases M, Q, Q2 with the toolchain `stable` of 2026-12-30: 15 red, reproduced before the fix).

**Cause:** cargo 1.101 writes no `debug/deps/` and no `debug/.fingerprint/`. `slot_evict_foreign_members`, `slot_evict_foreign_build_scripts` and `slot_drop_incremental` in `scripts/slot-pool.sh` looked for the old directories, found none and said nothing.

**The layout of cargo 1.101.0**, read off trees built by `build`, `check`, `clippy`, `doc`, `test` and `--target` on 2026-12-30:
- `<profile>/build/<package>/<hash>/fingerprint/`: what `.fingerprint/<package>-<hash>/` held.
- `<profile>/build/<package>/<hash>/out/<crate>-<hash>.d`: the dep-info; `<binary>.d` and `build_script_<name>.d` carry no hash. rustdoc writes none.
- `<profile>/build/<package>/<hash>/run/`: only for the run of a build script, whose `out/` is its OUT_DIR.
- As before: `<profile>/incremental/`, `<profile>/examples/`, `<profile>/.cargo-lock`, `<profile>/<binary>` (also `CARGO_BIN_EXE_*`, so the test pins stay where `slot_drop_pins` looks), and all of it under `<triple>/<profile>/`.

**Fix:** 1a0e62376. At a change of checkout a unit stays only when its dep-info names a source under the cargo home. That holds in both layouts, side by side in one tree too. An unknown directory of a profile is evicted, with a line that names it. The review found a hole of the old layout as well: the build script of a member that never compiled (a failed build, `cargo doc`) kept its OUT_DIR for the next checkout; closed by the same rule.

**Verified:** `tests/gate-slot.sh` 1131 passed, 0 failed with cargo 1.99.1 (the pin) and with 1.101.0 (`GATE_TEST_TOOLCHAIN=stable`). Case P2 covers both layouts and an unknown one by fixture, with any toolchain; Q5 runs M and Q with `stable` when it is 1.101 or later. Each mutation of an eviction branch turned at least one check red. On real trees only the workspace crates compiled again; on a copy of a real slot (1078 units) the evictions took 0.37 s, 0.60 s before.

**Limit:** units that a later cargo keeps outside the profile directories, or in a separate `build.build-dir`, are not seen. `scripts/gate_pool_log.py` still counts the old layout only; it is a figure in the pool log, no correctness.

## Closed

Fixed in 1a0e62376: the evictions read both target layouts and trust no unknown one.
