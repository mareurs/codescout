---
kind: entry
status: recorded
title: 'T-009: workspace onboarding HARD-GATE checked one topic per project'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-009
**Tool:** memory
**Verdict:** wrong-tool
**Summary:** Workspace onboarding HARD-GATE used mcp__codescout__memory(read) as a single read per project; the gate logic should have been a 6xN matrix (all required topics x all projects).
**Prompt gap:** workspace_onboarding_prompt.md HARD-GATE language said 'verify project-overview' rather than 'verify all required topics'. Fixed 2026-05-07 with a Phase 4 read-back loop.

### T-009 — workspace onboarding HARD-GATE checked one topic per project
**Tool:** mcp__codescout__memory (read)  
**Verdict:** wrong-tool — gate logic was a single read per project; should have been a 6×N matrix.  
**Prompt gap:** workspace_onboarding_prompt.md HARD-GATE language was "verify project-overview" rather than "verify all required topics". Fixed 2026-05-07 with Phase 4 read-back loop.
