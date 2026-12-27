---
kind: entry
status: dropped
title: the prompt has the agent write the workspace memories and the system prompt
closed: 2026-12-27
created: 2026-12-14
entry_kind: feature
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

The prompt has the agent read the project memories, write five workspace memories, write `.codescout/system-prompt.md` with `create_file`, and verify both.

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
