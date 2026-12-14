---
kind: entry
status: dropped
title: 'Gate speed measurements (2026-11-01): The 12 s tests (tools::config::tests::projectstatus*, ~26 tests >= 15 s under nextest)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- One alone: 12.0 s in both runners -> a fixed cost, not contention.
- gdb stack: retrieval::index_state::build_id_of (src/retrieval/index_state.rs) SHA-256 of /proc/self/exe via exe_build_id OnceLock, called from current_writer(). The lib test binary is 402 MB and sha2 is opt-level 0 in the dev profile (Cargo.toml has no [profile.dev.package.*] override). Release binary ~62 MiB hashes in 46 ms.
- Paid once per process: once under libtest, once per test under nextest.
- The 10 s futex ETIMEDOUT in strace is tokio's blocking-pool idle keep-alive, harmless.
- FIXED (branch feat/gate-nextest-20261101, commit 2a4198ab1): `[profile.dev.package.sha2] opt-level = 3`. tools::config::tests::project_status_compact_shape 11.815 s -> 0.564 s (same test, same runner, alone).

**Part of:** [[gate-speed-measurements-2026-11-01]]

## Closed

Archived 2026-12-14 at the operator's word. A measurement of the gate of 2026-11-01 (2007 s with libtest, 500 s with nextest, under heavy load). scripts/gate.sh has been rewritten since (a leased slot pool, a lean and a default lane), so the numbers no longer describe it.
