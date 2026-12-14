---
kind: entry
status: dropped
title: 'Gate speed measurements (2026-11-01): libtest vs nextest on the same lib binary (default features)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- nextest (process per test): 72.3 s and 72.0 s (second run at load median 37.9), 79.9 s in the rusage run. 8192/8192 passed every time.
- libtest (`cargo test --lib`, one process, 64 threads): 405.4 s (load median 20.8), 369.4 s, 574.8 s (load median 44). 8190 passed, 2 failed for unrelated reasons (below).
- Per-test, libtest via `RUSTC_BOOTSTRAP=1 <bin> -Z unstable-options --report-time`: sum 17,207 s vs nextest 2,489 s. Examples: librarian::tools::artifact::tests::every_action_labelled_schema_key_is_honored_by_that_action 286.1 s vs 3.8 s; librarian::tools::read_door_tests::read_door_site_table 233.8 vs 4.4.
- rusage (python os.wait4; /usr/bin/time is not installed): libtest wall 575 s, user 776 s, SYS 6007 s, 52.4M voluntary ctx switches, maxrss 2306 MiB. nextest wall 80 s, user 1074 s, sys 280 s, 1.0M voluntary.
- So libtest spends ~89% of its CPU in the KERNEL. Mechanism NOT proven (no perf, /proc/<tid>/stack needs root). Evidence: 120 s wchan sample, ~52 threads runnable per sample while sys >> user; 39 samples in lock_mm_and_find_vma (page fault waiting on mmap_lock); 3.0M minor faults. Best hypothesis: mmap_lock contention in one shared address space (page faults vs thread-stack mmap/munmap; libtest spawns a thread per test).
- REFUTED: glibc returning memory (GLIBC_TUNABLES mmap_threshold=32MiB, trim_threshold=16GiB) -> sys 7226 s, wall 999.6 s, maxrss 7797 MiB. Worse, not better. The lib test binary uses glibc malloc (jemalloc is set only in src/main.rs).

**Part of:** [[gate-speed-measurements-2026-11-01]]

## Closed

Archived 2026-12-14 at the operator's word. A measurement of the gate of 2026-11-01 (2007 s with libtest, 500 s with nextest, under heavy load). scripts/gate.sh has been rewritten since (a leased slot pool, a lean and a default lane), so the numbers no longer describe it.
