---
kind: entry
status: not-a-friction
title: '`symbol_not_found` did-you-mean drops the `tests/` prefix'
closed: 2026-12-08
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-08 inbox -> not-a-friction codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-08
tool: edit_code
---

**Observed:** 1 row sampled (204001)

**Why it waits:** One row.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Not reproduced, 2026-12-08. The sampled row 204001 is gone: usage.db now holds rows 280078 to 563090. Five later `symbol_not_found` calls on `edit_code` with a `tests/<name>` symbol (rows 464749, 472380, 480127, 497836, 540438) all got a suggestion that was right: it either put in the real module name (`prepare_tests/prepare_hashes_a_committed_symbol`) or dropped a `tests/` prefix that the file does not have (`tests/with_a_doc_tool/assert_worktree_refusal` in `src/tools/memory/tests/intent.rs`). No call shows a suggestion that drops a correct `tests/`. Limit: rows 464749 and 472380 ran in worktrees that no longer exist, so I read the answers, not the files they ran on. Reopen with a row that shows a correct prefix dropped.
