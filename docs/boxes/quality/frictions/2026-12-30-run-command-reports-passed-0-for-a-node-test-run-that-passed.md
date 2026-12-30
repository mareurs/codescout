---
kind: entry
status: inbox
title: run_command reports passed 0 for a Node test run that passed 140 tests
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:c5319160-4d13-4180-a2ab-b24ae36d99a4'
session: c5319160-4d13-4180-a2ab-b24ae36d99a4
severity: low
status_since: 2026-12-30
tool: run_command
---

**Seen 2026-12-30**, codescout 0.15.0: `run_command` with `npm test -- <files> 2>&1` (Node's built-in test runner, `node --test`) answered `{"type": "test", "exit_code": 0, "passed": 0}` with no failure count. The buffered output ended with `ℹ tests 140`, `ℹ pass 140`, `ℹ fail 0`.

**Cost:** one extra call to read the buffer. A reader who trusts `passed: 0` concludes that no test ran.

**Likely cause, not checked in the source:** the test summary knows other runners' formats. When it recognizes no result line, it should give no count.
