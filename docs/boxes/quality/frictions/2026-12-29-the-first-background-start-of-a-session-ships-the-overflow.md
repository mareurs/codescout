---
kind: entry
status: fixed-verified
title: 'The first background start of a session ships the overflow guide: the @bg_ handle in output_id counts as an overflow'
closed: 2026-12-29
created: 2026-12-29
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-29
tool: run_command
---

**What happened (dogfood 2026-12-25):** `run_command(run_in_background=true)` as the first `output_id` of a session returned the job handle plus two guide sections of `progressive-disclosure` (Output budgets, Reading a buffer; about 1.7 KB about `json_path` on `@tool_` buffers). Nothing had overflowed, and the wake hint, the useful part, stands behind them.

**Cause, read in the code 2026-12-29 (7d5635f57):** `src/tools/core/types.rs`, the `overflowing:` field of `PostCtx`: it is true when the reply holds a string `output_id`. A background start sets `output_id` to `@bg_…` (`src/tools/run_command/inner.rs:507`), so it passes for an overflow.

**Fix:** a handle that starts with `@bg_` is not an overflow. Test: a background start on a fresh ledger ships no `progressive-disclosure` section, and the next real overflow does.

## Now

Fixed on `experiments` in merge `6ed2b1e03` (`tree-depth-and-bg-overflow`, commits `6cf06cffb`, `317bcbd8c`):
- `PostCtx::overflowing` (`src/tools/core/types.rs`) and `LibrarianAdapter::relevant_guide_topic` (`src/tools/librarian_adapter.rs`) no longer treat `@bg_` handles as overflow, so a background start on a fresh ledger ships no `progressive-disclosure` guide section while the next real overflow (`@cmd_`/`@tool_`/`@file_`) still does.
- Also fixed `src/usage/mod.rs` (`overflowed = 0` for `@bg_` starts while preserving `emitted_output_id`) and `scripts/measure_buffer_misuse.py` (NULL-safe exclusion of `@bg_` rows for cross-build comparability; `12` Python tests green).
- Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed build 2fa194028 (2026-12-29): the first background run_command of the newly swapped server returned @bg_c121b093 with no overflow guide auto-injected, and usage.db recorded overflowed=0 with emitted_output_id='@bg_c121b093' (row 1063574).
