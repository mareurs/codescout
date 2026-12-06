---
kind: entry
status: dropped
title: 'A params ledger is more than its file: trackers apply would drop the typed fields and the status'
closed: 2026-12-06
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-06 open -> dropped codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

**Measured 2026-11-26 on `claim-decay` (6 entries, read-only):** `codescout trackers inventory docs/trackers/claim-decay.md` reads the 6 `## DC-n` sections from the body and finds `raw_status` only for [[2026-11-25-dc-2-bug-file-citations-written-at-a-future-archive-path-the:DC-2]] (`check-shipped`). The params row of the same entries holds 18 fields (`decay_kind`, `surface`, `repair_trigger`, `automatable`, `found_by`, `cost`, `status`, `asserted`, `actual`, ...). [[2026-11-25-dc-1-server-rs-calls-tracker-conventions-10-4-kb-it-is-33-4:DC-1]] has `status: fixed-once` in params and `raw_status: null` in the body.

**Consequence:** a move by `trackers apply` keeps the text and loses the typed fields and, for most entries, the status. The same holds for the other five ledgers of E7b-3 (270 entries). The move needs both sources, joined by old id.

**Rule:** before a params ledger moves, compare its params fields with what the body says on its own (`inventory` for the body, the catalog read-only for the row). If the row holds a field the body does not, the move is a script with `verify`, not `apply`. Related entry: [[2026-11-25-trackers-inventory-and-the-skill-do-not-see-a-params-ledger]].

## Closed

The params rows lived only in the old catalog, which no command reads after E8-6 (`d61a68179`), and `trackers apply` no longer reads it (`8fa9fe8e1`); there is no second source left to compare.
