---
kind: entry
status: promoted
title: 'RC-39: The judge-channel control (412 vs 412 tokens) could not show synced skills add nothing: both directories'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-39
**Author:** 571eb3d6
**Bug:** [[2026-09-25-the-judge-channel-check-does-not-see-synced-claude-ai-skills]]
**Date:** 2026-09-26
**Fix:** 90e0965d (patch-id b8b24b99bf25fca1c21248b02772c064a7a71ce5)
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-labelling-preflight-review.md
**Title:** The judge-channel control (412 vs 412 tokens) could not show synced skills add nothing: both directories synced them
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A control isolates exactly what it varies

### RC-39 — The judge-channel control (412 vs 412 tokens) could not show synced skills add nothing: both directories synced them

**Missed:** the control never removed the suspected injection, and equal token counts do not mean equal content.
**Found by:** reading the probe and the design of the comparison.
**Lesson:** a control must remove the suspected mechanism while holding everything else fixed. The blocked-sync control (`90e0965d`) did.
