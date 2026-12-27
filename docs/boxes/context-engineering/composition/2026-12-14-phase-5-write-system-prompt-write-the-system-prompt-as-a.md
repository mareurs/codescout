---
kind: entry
status: dropped
title: 'phase-5-write-system-prompt: write the system prompt as a file'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-phase-5-write-system-prompt-write-the-system-prompt-as-a/phase-5-write-system-prompt.md sha256:66b07a43fd954c21075d7c46bf8812880aeab546ec77fcb4096f5195a53fc0e5
closed: 2026-12-27
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

**Holds:** Write the system prompt with `create_file` to `.codescout/system-prompt.md`, not as a memory topic.

**Part of:** [[2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response]]

**Provides:** [[2026-12-14-the-prompt-has-the-agent-write-the-workspace-memories-and]]

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
