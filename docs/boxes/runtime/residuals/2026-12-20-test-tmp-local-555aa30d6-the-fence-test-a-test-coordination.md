---
kind: entry
status: done
title: 'test-tmp-local (555aa30d6): the fence test a_test_coordination_root_lies_in_the_temp_dir was merged without being compiled'
closed: 2026-12-21
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-21 open -> done codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-21
---

**What is left:** the user asked to merge while the gate pool was full, so the change to `coordination_root()` (`std::env::temp_dir()`) and the new test in `src/tools/native_provenance_fence/tests.rs` were not compiled. rustfmt --check passed; the script tests are green (gate-slot 794/794, test_python_runner 73/73).

**Done-condition:** `scripts/with-slot.sh cargo test --no-default-features --lib native_provenance_fence` runs green on experiments (the main checkout's .cargo/config.local.toml makes TMPDIR a disk folder, so the test checks something), or the next gate's lean and default lanes are green; then close this entry with the run.

## Closed

Verified 2026-12-21 12:02 on experiments: `env -u TMPDIR CARGO_BUILD_JOBS=2 scripts/with-slot.sh cargo test --no-default-features --lib native_provenance_fence` -> 21 passed, 0 failed, cargo exit 0 (log ~/.cache/codescout-test-tmp/fence-green2.log). `a_test_coordination_root_lies_in_the_temp_dir` passed. The run left its two fence roots (`codescout-native-provenance-test-153814-...-ThreadId(14|15)`) in ~/.cache/codescout-test-tmp, the TMPDIR of .cargo/config.local.toml, and none in /tmp, so with-slot.sh read the file with TMPDIR unset. A first attempt at 11:50 was stopped by earlyoom (SIGTERM to rustc, RSS 1.7 GiB, MemAvailable 2 GiB): KNOWN as frictions/2026-12-20-with-slot-sh-starts-a-compile-with-no-memory-check-earlyoom.
