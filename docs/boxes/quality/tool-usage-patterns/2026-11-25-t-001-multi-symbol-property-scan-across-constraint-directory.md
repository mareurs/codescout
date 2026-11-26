---
kind: entry
status: recorded
title: 'T-001: Multi-symbol property scan across constraint directory'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-001
**Tool:** grep
**Verdict:** legitimate
**Session:** 64618681 (Kotlin backend, 2026-05-03)
**Summary:** Multi-symbol property scan across a constraint directory (pattern `isManual|isPinned|isStage|lessonType|...`, path-scoped to ktor-server solver/constraints). Initially flagged debatable in favour of semantic_search; live verification 2026-05-03 showed semantic_search('constraint checks manual or pinned lesson') returned test files, loaders and docs and missed the core constraint files, while scoped grep gave 48 directly actionable hits. grep was correct.
**Prompt gap:** none — verdict line states 'no prompt gap'

### T-001 — Multi-symbol property scan across constraint directory

**Valid:** dated 2026-10-01
**Session:** 64618681 (Kotlin backend, 2026-05-03)  
**Pattern:** `isManual|isPinned|isStage|lessonType|LessonType|manual|stage.*lesson|MANUAL|PINNED`  
**Path:** `ktor-server/.../solver/constraints` (directory)

Agent needed to find *which constraint files* reference policy-related fields simultaneously.
Initial assessment flagged this as debatable (suggested semantic_search instead).

**Verified 2026-05-03 via live exploration:** `semantic_search("constraint checks manual or
pinned lesson")` returned test files, loaders, docs — missed the core constraint files.
`grep` with scoped path gave 48 directly actionable hits. **grep was correct.**  
**Verdict:** legitimate — no prompt gap. *Re-checked 2026-10-01: the always-loaded quickref (`src/prompts/source.md:22-23`) still routes a concept to `semantic_search` and an exact string/regex to `grep`, which is the choice made here. The `semantic_search` miss and the 48 hits are a 2026-05-03 observation of another repository and were not re-run.*
