---
kind: entry
status: open
title: A send that may have landed is never retried, and the result says how sure it is
codescout: unverified
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: session-bridge/send_message; claude-artifacts/db_write
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `send_message`: "Returns queued, observed or unknown evidence; never retries a possibly enqueued message." `db_write` `idempotencyKey`: "Retrying with the same key returns the first write's result instead of writing again".

**Pattern:** graded delivery evidence, and a key that makes a retry safe where retry is wanted.

**codescout:** unverified.
