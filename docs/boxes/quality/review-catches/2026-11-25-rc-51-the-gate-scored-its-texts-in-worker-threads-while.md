---
kind: entry
status: promoted
title: 'RC-51: The gate scored its texts in worker threads, while parity was checked in the main thread'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-51
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** The gate scored its texts in worker threads, while parity was checked in the main thread
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A threshold decision is only as sound as the numbers it compares

### RC-51 — The gate scored its texts in worker threads, while parity was checked in the main thread

**Missed:** bit-equality across threads was assumed, never measured.
**Found by:** reading where `sel.sweep` calls the judge.
**Lesson:** compute the scores the verdict reads on the same path that parity verified.
