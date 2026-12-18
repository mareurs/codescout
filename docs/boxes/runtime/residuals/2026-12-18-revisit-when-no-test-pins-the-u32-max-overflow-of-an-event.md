---
kind: entry
status: done
title: 'revisit_when: no test pins the u32::MAX overflow of an event wait in the hot view or check'
closed: 2026-12-18
created: 2026-12-18
direction: box
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> done codescout:53442150-b8fe-42da-8e11-5db8672645c2'
source: final review of revisit-when (merged 7038fa19e)
status_since: 2026-12-18
---

`entry::revisit_date` uses `checked_add_days`: a `stale_after` near `u32::MAX` days gives `None`, so the entry is never due. Only the unit test of `revisit_date` covers it; no test drives it through the hot view or `check`.

Related: in `src/librarian/lifecycle/hot_view.rs` (near line 196) such an entry has `row.revisit_by == None`, so the hot view counts it as unclassified, although it has a `revisit_when`. The footer then says it has neither key, which is false.

Also untested: a blank or multi-line `revisit_when` given through `box add --revisit_when` (the parse test covers the reader only).

Done when a hot-view test and a `check` test pin the overflow case, the hot view counts an event wait with no computable date apart from an entry with neither key (or says why), and a CLI test refuses a blank phrase.

## Closed

Fixed in 95150c7ae (gate green).
