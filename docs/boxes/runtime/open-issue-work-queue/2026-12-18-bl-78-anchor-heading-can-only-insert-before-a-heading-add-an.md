---
kind: entry
status: dropped
title: 'BL-78: anchor_heading can only insert before a heading; add an end-of-body anchor'
closed: 2026-12-29
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-29 open -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Phase:** 3. **Bug:** [[2026-12-17-anchor-heading-inserts-only-before-a-heading-so-a-ledger]]

**Next:** Add an explicit end-of-body anchor (a sentinel such as `$end` or an `anchor_position` field) handled in entry_section.rs:735 and append_entry.rs:161; the name is a minor choice.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: src/librarian/text/entry_section.rs:735-742 `splice_pending_section` hardcodes `insert_before`; src/librarian/tools/append_entry.rs:161-176 requires the title, body and anchor_heading trio; no end anchor anywhere in src/librarian. Moved to phase 3 the same day: in usage.db, `doc` `append_entry` with `anchor_heading` ran 56 times, the last on 2026-11-24, and not since, because box entries replaced the append-only flat trackers this fix serves. Decide: wontfix, or keep for a flat ledger that still needs it.

## Closed

The bug is closed wontfix since 2026-12-18 on measured disuse ([[2026-12-17-anchor-heading-inserts-only-before-a-heading-so-a-ledger]]); this row was left open.
