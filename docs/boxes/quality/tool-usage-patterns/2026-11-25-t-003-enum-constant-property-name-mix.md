---
kind: entry
status: recorded
title: 'T-003: Enum/constant + property name mix'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-003
**Tool:** grep
**Verdict:** legitimate
**Session:** 64618681 (Kotlin backend, 2026-05-03)
**Summary:** Teaching-day constraint search mixing enum/constant values (SATURDAY, SUNDAY — legitimate grep targets) with property names (isTeachingDayOfWeek, teachingDays — where symbols/references would be more precise). Verdict recorded as 'legitimate for the constant portion'.
**Prompt gap:** Enum/constant values are not explicitly listed as valid grep targets in Iron Law #7.

### T-003 — Enum/constant + property name mix
**Session:** 64618681 (Kotlin backend, 2026-05-03)  
**Pattern:** `isTeachingDayOfWeek|teachingDays|weekend|dayOfWeek|SATURDAY|SUNDAY`  
**Path:** same constraints directory

Task shifted to teaching-day constraints. Mixed bag: `SATURDAY`/`SUNDAY` are enum values
(legitimate grep targets); `isTeachingDayOfWeek` and `teachingDays` are property names
(symbols/references would be more precise).  
**Verdict:** legitimate for the constant portion — prompt gap: enum/constant values not
explicitly listed as valid grep targets in Iron Law #7.

---
