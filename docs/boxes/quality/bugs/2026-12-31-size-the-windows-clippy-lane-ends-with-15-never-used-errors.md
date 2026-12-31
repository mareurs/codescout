---
kind: entry
status: fixed
title: 'size: the Windows clippy lane ends with 15 never-used errors in the lib tests, behind the compile errors that hid them'
closed: 2026-12-31
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:442f0c8f-de63-46dc-98b6-4c274c76b45c'
- '2026-12-31 open -> fixed codescout:442f0c8f-de63-46dc-98b6-4c274c76b45c'
severity: med
status_since: 2026-12-31
---

**Summary:** `clippy --all-targets -- -D warnings` for `x86_64-pc-windows-gnu`, which the CI lane `windows-gnu` runs, ends with 15 `never used` errors in the lib tests. Until 2026-12-31 they were hidden behind compile errors of the same target (see [[2026-11-23-the-windows-lib-test-binary-does-not-compile-unix-only-test]], which came back and is fixed on the branch `audit-siblings`).

**Symptom:** the item is built under `test`, but each test that uses it is for unix or Linux only:

- src/cli/boxes/liveness.rs:91:7: constant `CMDLINE_READ_MAX` is never used
- src/cli/boxes/liveness.rs:95:8: struct `LockHolder` is never constructed
- src/cli/boxes/liveness.rs:103:7: constant `AGY` is never used
- src/cli/boxes/liveness.rs:111:7: constant `CODEX` is never used
- src/cli/boxes/liveness.rs:121:15: function `lock_live_sessions_in` is never used
- src/cli/boxes/liveness.rs:157:4: function `lock_holder` is never used
- src/cli/boxes/liveness.rs:176:4: function `lock_id` is never used
- src/librarian/derived/query.rs:196:15: function `is_skipped` is never used
- src/librarian/derived/query.rs:205:15: function `is_outside_key_space` is never used
- src/librarian/lifecycle/timeline/load.rs:856:19: associated function `with_cache_path` is never used
- src/librarian/tools/mod.rs:235:19: method `with_opted_in_checkouts` is never used
- src/lsp/client.rs:752:19: method `language` is never used
- src/server.rs:1479:14: associated function `race_against_cancel` is never used
- src/server.rs:12435:14: function `pinned_ack_replay` is never used
- src/tools/output_buffer.rs:3131:11: constant `FACT` is never used

**Reproduction:** `scripts/build-windows.sh clippy --all-targets -- -D warnings` (MinGW, or a stub C compiler for a type check only, with `RUSTC_WRAPPER=`).

**Fix:** None yet. Give each item the cfg of the tests that use it (`all(test, unix)` or `any(target_os = "linux", all(test, unix))`), and run the command until it exits 0.

## Closed

Fixed in 32076d9e7: each item has the cfg of the tests that use it. `build-windows.sh clippy --all-targets -- -D warnings` exits 0 (type check with a stub C compiler; no Windows test was run).
