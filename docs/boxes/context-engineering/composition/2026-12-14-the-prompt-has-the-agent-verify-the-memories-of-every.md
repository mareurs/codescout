---
kind: entry
status: dropped
title: the prompt has the agent verify the memories of every project by reading them back
closed: 2026-12-27
created: 2026-12-14
entry_kind: feature
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

The prompt has the agent read each topic back into a coverage matrix of three states, retry twice per failed project, and abort when cells stay MISSING.

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
