---
kind: entry
status: done-archived
title: 'BL-19: overflow envelopes with no compact summary waste a whole call'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-19
**Task:** Overflow envelopes with no compact summary waste a whole call returning only a handle
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-content-free-overflow-envelope-costs-a-round-trip]]
**Next:** Done, archived — all three fixes. Fix 2: matched titles/ids/status for find, section headings with level markers for get; the truncation warning is now an additional line that LEADS (truncate_compact cuts from the tail, [[2026-11-26-bl-8-truncate-compact-cuts-from-the-tail-destroying-the:BL-8]]). Trap avoided: format_compact REPLACES the generic fallback, so the summary composes rather than returning Some and dropping fix 1's key list. Fix 3 was re-scoped by running librarian(context) live: it previewed nothing of the 15KB markdown field that WAS the answer, and it dropped $.overflow.hint reporting 40 of 50 candidates omitted with discovery capped — a correctness bug the plan had not named, because the whole function was gated on inner_name==artifact. Gate: 3973 tests, clippy, fmt.

### BL-19 — overflow envelopes with no compact summary waste a whole call
**done**
