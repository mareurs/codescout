---
kind: entry
status: done
title: 'revisit_when: four doc comments still name only revisit_by'
closed: 2026-12-18
created: 2026-12-18
direction: box
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:direction codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:source codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> done codescout:53442150-b8fe-42da-8e11-5db8672645c2'
source: final review of revisit-when (merged 7038fa19e)
status_since: 2026-12-18
---

These doc comments say a blocked or deferred entry needs `revisit_by`; since `7038fa19e` it needs `revisit_by` or `revisit_when`:

- `src/librarian/lifecycle/schema.rs:85`: "`blocked` and `deferred` entries must carry a `revisit_by` date."
- `src/memory/intent/boxes.rs:1298`: "`revisit_by` can be moved to a date that is not past ..."
- `src/cli/boxes/natural.rs:8` and `:22`: "a status ... that needs a `revisit_by`".

Done when each names both keys. Text only; no behaviour changes.

## Closed

Fixed in 95150c7ae (gate green).
