---
kind: entry
status: fixed-verified
title: edit_code and edit_file timed out at 60s and wrote nothing while the language server started in a new worktree
closed: 2026-12-29
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:37ed5c1c-a3f6-44a8-aebc-185963388530'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-29
---

In a linked worktree, one edit_file (imports of a .rs file) went through, but two edit_code calls (replace and insert) and one edit_file in the same batch returned "timed out after 60s". None of the three changed the file. The error names tool_timeout_secs, not whether a write happened; a git diff was needed to know. Sending the edits again with edit_file worked.

**Promoted from:** scratch box of session 097928bc-cddd-4b86-94ea-4b1edcde9ae7, entry 2026-12-26-edit-code-and-edit-file-timed-out-at-60s-and-wrote-nothing

## Now

Fixed on `experiments` in merge `68eb258c4` (commits `f44097395`, `b49f271ae`, `2cd21f910`; Opus High r2 `APPROVE`; post-merge `17/17` `server::exit_rows_tests` + `usage::db` and `clippy --lib -- -D warnings` green):

1. `edit_code` now runs pre-lock LSP startup & `document_symbols` warmup in `src/server.rs::dispatch_tool_call` before acquiring `WriteGuard`, sharing the single `tool_timeout_secs` budget, cancellation token, and total `usage.db` latency clock (`UsageRecorder::record_content_since`), so cold `rust-analyzer` startup in a linked worktree no longer starves sibling `edit_file` / `create_file` calls; non-timeout warmup errors fall through to `edit_code`'s own retry loop.
2. Added per-call atomic `WriteProgress` (`src/tools/core/write_progress.rs`) instrumented across every disk-write path in `edit_file`, `edit_markdown`, `create_file`, and `edit_code` (`BeforeWrite` / `Writing` / `Written`, reset to `BeforeWrite` on clean rollback), while uninstrumented tools stay `Unknown`. `ToolTimedOut` now states explicitly whether nothing was written, a write was in progress, or changes were already written before the timeout (preserving `tool_timeout` classification in `usage::db::normalize_err_family`).

Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed build 2fa194028 (2026-12-29): with a slow fake rust-analyzer on PATH and tool_timeout_secs=2, concurrent edit_file succeeded immediately on src/lib.rs without blocking on edit_code's LSP warmup, and edit_code timed out at 2.17s reporting exact write-state ("Tool 'edit_code' timed out after 2s. Nothing was written to disk.").
