---
kind: entry
status: dropped
title: A send that may have landed is never retried, and the result says how sure it is
closed: 2026-12-13
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> dropped codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
retrieved: 2026-12-13
source: session-bridge/send_message; claude-artifacts/db_write
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `send_message`: "Returns queued, observed or unknown evidence; never retries a possibly enqueued message." `db_write` `idempotencyKey`: "Retrying with the same key returns the first write's result instead of writing again".

**Pattern:** graded delivery evidence, and a key that makes a retry safe where retry is wanted.

**codescout:** partial. codescout has no tool that sends a message. For writes: `box add` refuses "a live entry with the same title" (`src/cli/boxes/core.rs:34`), so a repeated add files nothing twice, and `src/cli/boxes/run_verb.rs:525` avoids a `NOT DONE` after a write because it "would invite a second run and duplicates". There is no idempotency key.

## Closed

The operator marked it on 2026-12-13: codescout has no tool that sends a message, and for its writes `box add` already refuses a live entry with the same title (`src/cli/boxes/core.rs:34`), so a repeated add files nothing twice.
