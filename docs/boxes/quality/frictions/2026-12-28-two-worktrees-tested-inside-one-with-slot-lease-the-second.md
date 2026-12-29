---
kind: entry
status: fixed-verified
title: 'Two worktrees tested inside one with-slot lease: the second run reused the first one''s binary and printed a green verdict'
closed: 2026-12-29
created: 2026-12-28
entry_kind: friction
log:
- '2026-12-28 inbox created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-29
---

**What happened:** check4.sh ran cargo test in mcp-surface-slim, then in home-without-activate, under one lease. Both share the leased target dir and the package hash, and the second tree's files were older than the build, so cargo printed "Finished in 0.46s" and ran the first tree's tests: 6762 passed, with none of the second branch's own tests in the output.
**What I did:** compared the counts, dropped the verdict, queued one lease per worktree, touched the sources and grep for the new test names.
**Worth keeping:** one lease per checkout; a green run counts only if the new tests are in its output.

**Promoted from:** scratch box of session ad5e0942-a8e5-49f6-b478-80972e2b1e72, entry 2026-12-27-two-worktrees-tested-inside-one-with-slot-lease-the-second

## Closed

Fixed in merge `e2dc3cbfc` (`with-slot-worktree-guard`: commits `c05a2f475`, `a6bdb2f4f`, `4b80aa344`, `017b29ff0`):
- `scripts/with-slot.sh` + `scripts/slot-bin/cargo` + `scripts/slot-pool.sh`: when the leased command is not `cargo` directly, `scripts/slot-bin/cargo` intercepts `cargo` on `PATH`, evicts & re-stamps via `lease_evict_lessee` whenever the checkout changes (`cwd` or `--manifest-path`; subdirectories of the same checkout do not evict), refuses a second concurrent checkout inside the same lease (exit `2`), stores live run records outside the slot dir (`<pool>/cargo-runs-<N>/`) with checkout + PID namespace so `cargo clean` during a live run keeps both the refusal and the slot's owner stamp, ignores exported `GIT_DIR`/`GIT_WORK_TREE` when determining the lessee, and `scripts/in-canon-ns.sh` enters the slot before starting namespaces.
- Verified on committed scripts: `tests/gate-slot.sh` `1036/1036` (new cases red first), `21/21` mutants killed, `tests/mutation-probe.sh` `144/144`, `tests/rb-guard.sh` `121/121`, 4 Python suites `153/153`, `committed_paths` `7/7`, plus 3 Opus review passes.
