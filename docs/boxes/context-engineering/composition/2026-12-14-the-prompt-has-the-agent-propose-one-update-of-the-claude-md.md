---
kind: entry
status: dropped
title: the prompt has the agent propose one update of the CLAUDE.md memory table
closed: 2026-12-27
created: 2026-12-14
entry_kind: feature
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

The prompt has the agent compute the memory table, show a diff, ask once with `[y/N]`, and apply it with `edit_file` only on `y`.

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
