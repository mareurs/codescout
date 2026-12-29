---
kind: entry
status: inbox
title: 'The first background start of a session ships the overflow guide: the @bg_ handle in output_id counts as an overflow'
created: 2026-12-29
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
severity: low
status_since: 2026-12-29
tool: run_command
---

**What happened (dogfood 2026-12-25):** `run_command(run_in_background=true)` as the first `output_id` of a session returned the job handle plus two guide sections of `progressive-disclosure` (Output budgets, Reading a buffer; about 1.7 KB about `json_path` on `@tool_` buffers). Nothing had overflowed, and the wake hint, the useful part, stands behind them.

**Cause, read in the code 2026-12-29 (7d5635f57):** `src/tools/core/types.rs`, the `overflowing:` field of `PostCtx`: it is true when the reply holds a string `output_id`. A background start sets `output_id` to `@bg_…` (`src/tools/run_command/inner.rs:507`), so it passes for an overflow.

**Fix:** a handle that starts with `@bg_` is not an overflow. Test: a background start on a fresh ledger ships no `progressive-disclosure` section, and the next real overflow does.
