---
kind: entry
status: fixed-verified
title: '`references` on a directory path says "unsupported language" with no hint'
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-28
tool: references
---

**Observed:** 1 row (229882)

**Why it waits:** One row.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Fixed in ebeabd5ea (patch-id 938f838b596e) on experiments: fix(symbol): a directory named like a source file is refused as a directory. Reviewed by an Opus reviewer by reading, and the commits passed the lean and default gate lanes and clippy.
