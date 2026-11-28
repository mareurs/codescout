---
kind: entry
status: fixed
title: 'the Windows lib test binary does not compile: unix-only test code without cfg(unix) in 5 files, plus a missing test_env and three unused-import or mut lints'
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `cargo clippy --all-targets` for the Windows target fails, so the Windows `test` lane (`.github/workflows/ci.yml:399`) and the Windows clippy lane (`ci.yml:749`, `build-windows.sh clippy --all-targets`) cannot build the lib test binary. The Linux gate cannot see this. Every developer whose change is checked by those CI lanes is affected.

**Symptom:** `scripts/build-windows.sh clippy --all-targets -- -D warnings` exits 101 with `error: could not compile codescout (lib test) due to 15 previous errors`. The errors:
- `error[E0433]: cannot find unix in os`: `src/librarian/tools/create.rs:2205` (and `from_mode` at `:2206`), `src/librarian/derived/at_commit.rs:912` (and `from_mode` at `:929`, `:932`, `:948`), `src/cli/boxes/batch.rs:1106`, `src/librarian/tools/state_at.rs:1166`, `src/librarian/tools/write_target.rs:410`, `:576`, `:638`.
- `error[E0425]: cannot find function test_env in this scope`: `src/server.rs:4064` (item at `src/agent/build_check.rs:1144`).
- `unused imports: FILE and repo_with`: `src/librarian/derived/guard.rs:266`; `unused import: committed_checkout`: `src/librarian/derived/vectors.rs:212`; `variable does not need to be mutable`: `src/memory/write_transaction.rs:163`.

**Reproduction:** In the worktree `.worktrees/e6b-derived-writes-20261123` at `69a71b32c` (branch `feat/e6b-derived-writes-20261123`, based on experiments `dd7ec039d`): `scripts/build-windows.sh clippy --all-targets -- -D warnings`. Log kept at `/dev/shm/task8-winclippy.log` (tmpfs, lost on reboot).

**Root cause:** Test code calls `std::os::unix::fs::symlink` or `PermissionsExt` without `#[cfg(unix)]`, and two imports and one `mut` are used only under unix cfg. Blame for two sites: `write_target.rs:410,576,638` from `27c9af124`; `create.rs:2205-2206` from `3e64b8eac` (2026-11-23). Both are ancestors of the E6b base `8fa5cc932`. The other sites were not blamed.

**Evidence:** The log above, from the E6b Task 8 fix round 1 (implementer report `task-8-report.md`, section "Fix round 1"). The E6b test file `create_derived_tests.rs` was gated in `69a71b32c` and no longer appears in the errors.

**Fix:** None yet. Gate each unix-only test with `#[cfg(unix)]` (the pattern at `src/librarian/tools/delete_derived_tests.rs:512`), move the lint-only imports under the same cfg, and look at `test_env` in `server.rs:4064`.

**Tests added:** None.

**Resume:** Check whether CI on experiments shows the Windows lanes red. Then gate the sites above and rerun `scripts/build-windows.sh clippy --all-targets -- -D warnings` until it exits 0.

## Closed

Fixed in b2a8abd12 (patch-id 46a2ab5d3aad) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed the Windows lib test binary compile failure. The measured red was `scripts/build-windows.sh clippy --all-targets -- -D warnings` at exit 101 with 18 lib-test errors plus 1 lib error. The fix is cfg(unix) gating. I gated the symlink and permission tests in at_commit, batch, root, write, write_t
