---
kind: entry
status: done
title: Four more fan-out tests race a fast member against a 1 to 2 s real budget
closed: 2026-12-30
created: 2026-12-29
direction: box
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: flaky-load-tests
status_since: 2026-12-30
---

Read during `flaky-load-tests` (`346dfff1e`), not reproduced yet: the same real-clock race against a 1 to 2 s fan-out budget exists in four other test files:
- `src/librarian/tools/doctor/umbrella_tests.rs`
- `src/librarian/derived/fanout.rs`
- `src/librarian/tools/find_derived_tests.rs`
- `src/librarian/tools/workspace_state_at.rs`

**Next step:** Switch each test to a paused tokio clock, wait until the fast member's blocking task completes, then advance the clock past the deadline.

## Closed

Fixed and merged in experiments (6ef84e233, branch fanout-load-tests, commit 8725e56f6): converted 8 tests across fanout.rs, doctor/umbrella_tests.rs, find_derived_tests.rs, and workspace_state_at.rs to `derived::fanout::held` with paused clocks and RAII release. Verified 119/119 targeted tests, 27/27 mutants killed, and 0/48 failures under heavy 1-core starvation (where old tests failed 47/48).
