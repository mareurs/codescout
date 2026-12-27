---
kind: entry
status: dropped
title: 'phase-2-orphan-detection: how orphans are found'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-phase-2-orphan-detection-how-orphans-are-found/phase-2-orphan-detection.md sha256:70b75e4997752ed6765284dabc0b7baccf852011339f0dad55cbc01dfa734332
closed: 2026-12-27
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 current -> dropped codescout:21158332-63f6-497d-9e17-a4afa3b29ed0'
status_since: 2026-12-27
---

**Holds:** The `## Phase 2` heading; list project directories, intersect them with the live list, and read the newest mtime of each orphan.

**Part of:** [[2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response]]

**Provides:** [[2026-12-14-the-prompt-has-the-agent-offer-once-to-delete-the-data-of]]

## Closed

Workspace onboarding now uses the single flow of printed steps, per-project prompts, and the synthesis file; workspace_onboarding_prompt.md is gone.
