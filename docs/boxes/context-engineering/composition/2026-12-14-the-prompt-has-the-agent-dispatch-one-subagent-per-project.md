---
kind: entry
status: dropped
title: the prompt has the agent dispatch one subagent per project in a parallel batch
closed: 2026-12-27
created: 2026-12-14
entry_kind: feature
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

The prompt gives a subagent prompt template with six memories, exploration steps, rules and a MANIFEST line, and holds Phase 4 until every subagent has returned.

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
