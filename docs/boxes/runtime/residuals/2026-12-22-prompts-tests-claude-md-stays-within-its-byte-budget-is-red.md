---
kind: entry
status: done
title: 'prompts::tests::claude_md_stays_within_its_byte_budget is red on experiments (6e0c750a5): CLAUDE.md 6812 B, 62 over its 6750 B budget, since peer commit 8a0e93dd0; not mine, not touched'
closed: 2026-12-22
created: 2026-12-22
entry_kind: residual
log:
- '2026-12-22 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
- '2026-12-22 open -> done codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
status_since: 2026-12-22
---

**Promoted from:** scratch box of session 5b880715-2b52-407d-8ea2-8d8b1de8e94b, entry 2026-12-21-prompts-tests-claude-md-stays-within-its-byte-budget-is-red (moved by the root view of session 0ce94214-127a-4c6c-942a-cb8e0be46caf)

## Closed

Stale when promoted. CLAUDE.md is 6741 B, under CLAUDE_MD_BYTE_BUDGET (6750, src/prompts/mod.rs:3662), since 9fbe95e99. Checked by size at 0221c78a3; the test itself was not run.
