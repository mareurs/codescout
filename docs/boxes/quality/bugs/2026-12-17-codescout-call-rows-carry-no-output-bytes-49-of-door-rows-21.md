---
kind: entry
status: fixed
title: 'codescout call rows carry no output_bytes: 49% of door rows, 21,212 of them call:doc, cannot say what the agent saw'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> landed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 landed -> fixed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: med
status_since: 2026-12-17
---

**Observed 2026-12-17** (`.codescout/usage.db`, table `tool_calls`, `called_at` from 2026-11-26, read-only SQL). Door rows (`client_name = 'door'`) with a `call:` tool name: 49,855. `output_bytes` is NULL on 24,608 of them (49%). By tool: `call:doc` 21,212, `call:box` 3,297, `call:py` 56, `call:search_by_description` 26, `call:librarian` 17. Server rows are complete: `claude-code` 100,561 of 100,561 and `codex-mcp-client` 11,328 of 11,328 carry `output_bytes`.

**Cause (read in code, not run).** `record_call` in `src/usage/door.rs` takes `output_bytes` only from an `output_bytes` key that the caller puts in its result (`result.get("output_bytes")`, about line 178). `codescout box` does that in `with_output_bytes` (`src/cli/boxes/mod.rs`, from `done.outcome.stdout.len()`). `CallRecord::write` in `src/cli/call.rs` passes the tool's result unchanged, so a `codescout call doc ...` row records none, though the door prints `stdout: v.to_string()` and knows its length.

**Why it matters.** The fix of FR-3 (`8b9e1c7f2`) says every row records `output_bytes`. For door rows of `call:*` it does not, so every rate that divides by `output_bytes` or counts bytes the agent read is blind to the most used door tool (`call:doc`). The re-measure of FR-3 on 2026-12-17 shows the symptom: `door` 23,961 of 47,915 rows (50%).

**Fix idea.** In `CallRecord::write`, or in the code that prints, give `record_call` the byte length of the printed stdout, the way the box door does. Keep NULL for an error, as `with_output_bytes` does. A test in `src/usage/door.rs` beside `output_bytes_of` can assert the column for a `call` row.

**Not examined.** Whether the 3,297 NULL rows of `call:box` are errors or a path that skips `with_output_bytes`; the cost of the extra `len()` is none, since the string exists.

**Relates to:** [[2026-11-10-usage-db-cannot-show-what-the-agent-saw]] (FR-3).

## Fix provenance

- **SHA:** `1f842f9bbab0c88710832f0c4782e94bf0867945` (`experiments`)
- **patch-id:** `598400b9e21cc45cdd22f9beefe9a1013f8afc79`

## Closed

Fixed in 1f842f9bb: `record_call` takes `output_bytes` as an argument, `codescout call` passes the length of the answer it prints (guide and teach lines included), and an error records none. Three unit tests and two mutations (no measurement; row written before the guide) cover it; the gate was green on the rebased branch. Not yet seen on a live row: the installed binary predates the fix, so new door rows carry output_bytes only after `./scripts/rb.sh` and `/mcp`.

## Now

Verified on a live row, 2026-12-17 16:57 UTC, with the binary built by `./scripts/rb.sh` after the merge of 1f842f9bb: `codescout call doc '{"action":"find",...}'` wrote `usage.db` row 630678 (`call:doc`) with `output_bytes = 253`, and the file the call printed holds 254 bytes (the answer plus the newline `println` adds). Rows 630675 and 630676 (`call:box`) hold 9439 and 7087. Rows written by the old binary stay NULL; the 3,297 `call:box` NULL rows from before were not examined.
