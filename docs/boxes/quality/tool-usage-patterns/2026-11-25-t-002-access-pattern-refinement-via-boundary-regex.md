---
kind: entry
status: recorded
title: 'T-002: Access-pattern refinement via boundary regex'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-002
**Tool:** grep
**Verdict:** debatable
**Session:** 64618681 (Kotlin backend, 2026-05-03)
**Summary:** Follow-up boundary regex (`manualPolicy\.|skipManual|isManual\b|\.isManual|...`) over the same constraints directory to distinguish method call from field access. references(symbol='isManual', path=<defining file>) would be more precise, but the agent did not yet know the defining file.
**Prompt gap:** After grep finds the files, the next step should be symbols(name=X) then references(symbol, path) — not another grep.

### T-002 — Access-pattern refinement via boundary regex
**Session:** 64618681 (Kotlin backend, 2026-05-03)  
**Pattern:** `manualPolicy\.|skipManual|isManual\b|\.isManual|isStage\b|\.isStage`  
**Path:** same constraints directory

Follow-up to [[2026-11-25-t-001-multi-symbol-property-scan-across-constraint-directory:T-001]]. Agent found the files and now wants to understand *how* `manualPolicy`
is accessed. Boundary regex (`\b`, `\.`) distinguishes method call vs field access.

`references(symbol="isManual", path=<defining file>)` would be more precise, but the agent
didn't know the defining file yet. The right sequence: `symbols(name="isManual")` to find
the defining file, then `references(symbol, path)` for call sites.  
**Verdict:** debatable — prompt gap: after grep finds the files, next step should be
`symbols(name=X)` → `references(symbol, path)`, not another grep.
