---
kind: entry
status: done
title: The build installed 2026-12-28 13:11 (3a53331e3) had no full gate
closed: 2026-12-30
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

The operator stopped the gate and asked for rb.sh only. Rust changed in 10 files since the last green gate (4f48d1c84).
What ran on that Rust: 7,479 lib tests and 44 tests of four test files, 0 failed. What did not: clippy, the --no-default-features build, the other test files.
The next `./scripts/gate.sh` on `experiments` covers it.

**Promoted from:** scratch box of session ad5e0942-a8e5-49f6-b478-80972e2b1e72, entry 2026-12-28-the-build-installed-2026-12-28-13-11-3a53331e3-had-no-full

## Closed

Covered by a later gate: 3a53331e3 is an ancestor of 3ed7cd087, whose gate is recorded green in [[2026-12-30-the-cap-on-rust-analyzer-servers-what-is-not-covered]].
