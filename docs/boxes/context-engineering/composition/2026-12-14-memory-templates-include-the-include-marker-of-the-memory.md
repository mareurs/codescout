---
kind: entry
status: dropped
title: 'memory-templates-include: the include marker of the memory templates'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-memory-templates-include-the-include-marker-of-the-memory/memory-templates-include.md sha256:ad33c2ae51123f31fe7605ae818aa44e184cc3d6e7ea852136f78bbb9c2f5d39
closed: 2026-12-27
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

**Holds:** The `{{include: memory-templates.md}}` line that the build replaces with the memory templates.

**Part of:** [[2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response]]

**Provides:** [[2026-12-14-the-prompt-says-that-a-workspace-onboards-by-its-own]]

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
