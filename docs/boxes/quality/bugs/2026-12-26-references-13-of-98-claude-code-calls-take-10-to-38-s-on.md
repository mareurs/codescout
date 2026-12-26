---
kind: entry
status: open
title: 'references: 13 of 98 claude-code calls take 10 to 38 s, on common identifiers and in concurrent pairs'
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-26
---

**Summary:** the tail that is left after the two fixes of [[2026-12-08-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]]. `.codescout/usage.db`, `tool_name=references`, `client_name=claude-code`, 2026-12-07 to 2026-12-20: 13 of 98 calls took 10 s or more (12 successes of 10.8 to 38.1 s, one `LSP request timed out after 30s`). None of them is a used-up settle wait (45 s).

**Cause (from the breakdown in that entry, not measured again):** the server time of `textDocument/references` on common identifiers, and calls that overlap in one session.

**Weight:** low. There were 98 calls in 14 days, and none from 2026-12-21 to 2026-12-26.
