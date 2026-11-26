---
kind: entry
status: promoted
title: 'RC-46: A failure after the gate''s reservation would lose all evidence, and errored rows kept only a count, never the'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-46
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** A failure after the gate's reservation would lose all evidence, and errored rows kept only a count, never the error
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-46 — A failure after the gate's reservation would lose all evidence, and errored rows kept only a count, never the error

**Missed:** output was captured in memory, and the gate code prints only a count of errored rows. A crash would have left a "running" file that could not be re-run.
**Found by:** reading the reservation and the capture paths.
**Lesson:** a one-shot run writes a crash record, holding the traceback, partial rows and error texts, before it re-raises.
