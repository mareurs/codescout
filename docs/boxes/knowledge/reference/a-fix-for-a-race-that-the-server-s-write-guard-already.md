---
kind: entry
status: in-force
title: A fix for a race that the server's write guard already prevents
anchors:
- src/server.rs#CodeScoutServer/acquire_write_guard_if_writing sha256:3876a73ada0a04df2a74e9930176097020b7bb99254118dc1ad9294f5407ba2c
- src/agent/write_guard.rs#acquire sha256:9d86f46351225385356c0dd559c445bab3a4dc01d9cf5082ed5138bccaad2d0d
created: 2026-12-24
entry_kind: reference
log:
- '2026-12-24 new created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 new -> in-force codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-24
status_since: 2026-12-24
---

Before diagnosing or fixing a concurrency bug inside a tool handler, check what the MCP dispatch layer in `src/server.rs` (`CodeScoutServer::acquire_write_guard_if_writing`) and `src/agent/write_guard.rs` (`acquire`, re-exported as `acquire_write_guard`) already holds above `call`. Any unit test that invokes an inner tool `call(&ctx, args)` directly must state which server-level guard it bypasses.

- **Measured incident (2026-11-17):** Bug `e620f5f67712182b` claimed two parallel `doc(create)` calls in different collections could share a key. A fix (`KEY_GATE`), mutation tests, three ~8-minute gate runs, and an Opus review all operated at the inner `call(&ctx, args)` layer (`check_key` and `write_new`), producing a test "reproduction" of a state production never permits.
- **Why production could not race:** Every write call runs under `CodeScoutServer::acquire_write_guard_if_writing` (`src/server.rs`) and `write_guard::acquire` (`src/agent/write_guard.rs`), which hold both an in-process async mutex and the cross-process `.codescout/write.lock` file lock for the entire call. Two creates in one project root never overlap, even across separate server processes.
- **Lesson for mutation testing:** A killed mutant proves the code under test matters at the seam where the test calls it; it does not prove production reaches that seam concurrently. Verify `is_write_call` and the write guard before building a tool-level lock (`feat/key-uniqueness-race-20261117` was dropped unmerged; the bug closed `wontfix`).

**Promoted from:** [[2026-11-17-a-fix-for-a-race-that-the-server-s-write-guard-already]]
