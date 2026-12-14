---
kind: entry
status: current
title: 'bg-job-step-read-after-wake: step 3: read the job after the wake'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-bg-job-step-read-after-wake-step-3-read-the-job-after-the/bg-job-step-read-after-wake.md sha256:7764a840239593c293ab1dfdbda9b8d141e48664a2d5c0770495638fb9be493b
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

**Holds:** Read with `tail -50 @bg_N`; the exit code is the last command's, so start the job without a pipe.

**Part of:** [[2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a]]

**Provides:** [[2026-12-14-the-prompt-teaches-the-background-job-sequence-of-start-end]]
