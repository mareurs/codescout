---
kind: entry
status: promoted
title: 'RC-48: ''Each checkpoint''s gate runs once'' depended on the paths the caller passed, not on the checkpoint'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-48
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** 'Each checkpoint's gate runs once' depended on the paths the caller passed, not on the checkpoint
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-48 — 'Each checkpoint's gate runs once' depended on the paths the caller passed, not on the checkpoint

**Missed:** the reservation was `<out-dir>/<filename stem>`, so another directory or a renamed copy would run the gate again.
**Found by:** reading how the reservation is keyed.
**Lesson:** key a run-once reservation to the thing run: a marker beside the checkpoint.
