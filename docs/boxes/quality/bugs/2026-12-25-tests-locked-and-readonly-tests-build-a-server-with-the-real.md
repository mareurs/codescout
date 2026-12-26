---
kind: entry
status: fixed
title: 'tests: locked_and_readonly_tests build a server with the real environment and publish a slot in the real state folder'
closed: 2026-12-26
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-26 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-26
---

**Seen:** 2026-12-25, `cargo test --lib -- server` on a machine with live sessions: a slot of the test process appeared in `~/.local/state/codescout/servers/`, and the sweep of a live server later moved it to `ended.log`.

**Cause:** `src/server/locked_and_readonly_tests.rs:23` and `:111` call `CodeScoutServer::from_parts`, which reads `ServerEnv::from_env()` (`src/server.rs:430`). The other server tests use `from_parts_with_env` with a temp environment (`test_env`).

**Fix:** use `from_parts_with_env` with `test_env(dir.path())` in both tests, and add a check that no test calls `from_parts`.

**Until then:** `cargo test --lib -- <filter> --skip locked_and_readonly`.

## Closed

Fixed in 15cc1baa2 + 22992177e (merged 82a25cba2, Claude Opus approved):
- Migrated both `src/server/locked_and_readonly_tests.rs` tests to `CodeScoutServer::from_parts_with_env` with tempdir-pinned `test_env` + `librarian_env`.
- Pinned `guide_rearm_dir` in `test_support::test_env` and migrated 5 other test environments (`src/peer/server.rs`, `src/peer/client.rs`, 3 restart tests in `src/server.rs`) onto `test_support::test_env`.
- Added workspace-wide guard `tests/server_env_isolation.rs` blocking `CodeScoutServer::from_parts`, `Self::from_parts`, `ServerEnv::from_env`, and `build_server_for` in test code (17 unit tests + 3 guard tests passed).
