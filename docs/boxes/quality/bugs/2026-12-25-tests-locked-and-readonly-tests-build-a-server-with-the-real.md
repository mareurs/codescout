---
kind: entry
status: open
title: 'tests: locked_and_readonly_tests build a server with the real environment and publish a slot in the real state folder'
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
severity: low
status_since: 2026-12-25
---

**Seen:** 2026-12-25, `cargo test --lib -- server` on a machine with live sessions: a slot of the test process appeared in `~/.local/state/codescout/servers/`, and the sweep of a live server later moved it to `ended.log`.

**Cause:** `src/server/locked_and_readonly_tests.rs:23` and `:111` call `CodeScoutServer::from_parts`, which reads `ServerEnv::from_env()` (`src/server.rs:430`). The other server tests use `from_parts_with_env` with a temp environment (`test_env`).

**Fix:** use `from_parts_with_env` with `test_env(dir.path())` in both tests, and add a check that no test calls `from_parts`.

**Until then:** `cargo test --lib -- <filter> --skip locked_and_readonly`.
