---
kind: entry
status: open
title: The slot eviction finds no unit of another checkout in the target layout of cargo 1.101
claimed_by: 9bb52739
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-30
---

**Symptom:** in a tree that cargo 1.101.0 built, a lease that changes checkout evicts nothing, and the second checkout runs the binary of the first (`tests/gate-slot.sh` cases M, Q, Q2 with the toolchain `stable` of 2026-12-30: 15 red).

**Cause:** cargo 1.101 writes `debug/build/<package>/<hash>/out/` and no `debug/deps/` or `debug/.fingerprint/`. `slot_evict_foreign_members`, `slot_evict_foreign_build_scripts` and `slot_drop_incremental` in `scripts/slot-pool.sh` look for the old directories, find none and say nothing.

**Not hit today:** the repository pins 1.99.1, and the real slots hold the old layout (1312 and 1298 `deps/*.d`, 0 units of the new one, 2026-12-30).

**When it bites:** at the next move of the pin in `rust-toolchain.toml`. `tests/gate-slot.sh` now builds its toy crates with the pinned toolchain, so the cases go red then.

**Fix:** read the new layout too, or refuse a tree that holds units and none of the known directories.
