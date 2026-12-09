---
kind: entry
status: recorded
title: 'T-004: Concept search scoped to known purpose directory'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-004
**Tool:** semantic_search
**Verdict:** wrong-tool
**Session:** 64618681 (Kotlin backend, 2026-05-03)
**Summary:** semantic_search('constraint checks manual or pinned lesson') at whole-codebase default scope returned 10 hits — tests, docs, loaders, ManualLessonPolicy config — but not the constraint implementation files (SchedulingPolicyConstraints.kt, LegalLimitConstraints.kt). grep with path= gave 48 hits, all constraint files. Root cause: semantic_search ranks on whole-codebase concept similarity (a soft ranking) while grep's path= is a hard filter, so distant conceptually-related files outrank local implementations. Verdict is 'wrong-tool for scoped directory search'; semantic_search still wins for whole-codebase concept discovery with no known path.

### T-004 — Concept search scoped to known purpose directory
**Session:** 64618681 (Kotlin backend, 2026-05-03)  
**Query:** `"constraint checks manual or pinned lesson"`  
**Scope:** whole codebase (default)

Agent (in original session) implicitly used semantic_search as a discovery tool. We ran
it explicitly in the verification exploration.

**What it returned:** 10 hits — test files, docs, loaders, ManualLessonPolicy config.
Did surface `ManualLessonPolicy.kt` but not the constraint *implementation* files
(`SchedulingPolicyConstraints.kt`, `LegalLimitConstraints.kt`, etc.).

**What grep gave:** `grep(pattern="\.isManual|\.isPinned", path="constraints")` → 48 hits,
all constraint files, directly actionable with file+line.

**Root cause:** semantic_search is trained on whole-codebase concept similarity. When the
target code is already in a known purpose directory, the embedding similarity pulls in
distant conceptually-related files (tests, docs, config) before the local implementations.
grep with `path=` is a hard filter; semantic_search is a soft ranking.

**When semantic_search wins:** whole-codebase concept discovery when you don't know which
directory to look in. "How does the solver handle room conflicts?" with no known path.  
**Verdict:** wrong-tool for scoped directory search.

---
