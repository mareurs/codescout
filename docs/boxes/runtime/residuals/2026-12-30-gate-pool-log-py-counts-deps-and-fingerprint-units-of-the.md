---
kind: entry
status: open
title: gate_pool_log.py counts deps and fingerprint units of the pre-1.101 Cargo layout only
claimed_by: 9bb52739
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `cargo-1-101-slot-eviction` (`1a0e62376`): `scripts/gate_pool_log.py` (`deps_stats` and `variant_summary`) still reads `<profile>/deps/` and `<profile>/.fingerprint/` only, not Cargo 1.101's `<profile>/build/<package>/<hash>/` layout. Affects pool log telemetry figures after `rust-toolchain.toml` moves to 1.101+.

**Next step:** Update `deps_stats` and `variant_summary` in `scripts/gate_pool_log.py` (with unit tests) to count Cargo 1.101's `build/<package>/<hash>/` units as well.
