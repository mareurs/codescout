---
kind: entry
status: promoted
title: 'RC-53: Failed instrument checks left no durable record, and the result file was not written atomically'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-53
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** Failed instrument checks left no durable record, and the result file was not written atomically
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-53 — Failed instrument checks left no durable record, and the result file was not written atomically

**Missed:** a refusal wrote nothing, so a retry was invisible, and a crash mid-write could leave a partial file.
**Found by:** reading the refusal and write paths.
**Lesson:** record every refusal, and write results with a temporary file and a rename.
