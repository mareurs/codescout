---
kind: entry
status: open
title: A tool that may only run when the user asked for it lists the words that count as asking
codescout: unverified
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/Workflow, EnterWorktree, ship
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Workflow`: "ONLY call this tool when the user has explicitly opted into multi-agent orchestration. … Explicit opt-in means one of:" (a list). `EnterWorktree`: "Never use this tool unless \"worktree\" is explicitly mentioned". `ship`: "Never call it yourself: only a line that the user types starts it."

**Pattern:** an explicit opt-in gate with an enumerated trigger list, so the model does not infer consent from a task that would benefit.

**codescout:** unverified.
