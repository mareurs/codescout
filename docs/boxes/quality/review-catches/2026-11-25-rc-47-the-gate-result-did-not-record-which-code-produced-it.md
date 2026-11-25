---
kind: entry
status: promoted
title: 'RC-47: The gate result did not record which code produced it, and could run from uncommitted bytes'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-47
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** The gate result did not record which code produced it, and could run from uncommitted bytes
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-47 — The gate result did not record which code produced it, and could run from uncommitted bytes

**Missed:** the header held data hashes only, and the script itself was uncommitted.
**Found by:** reading the header fields.
**Lesson:** refuse to run a one-shot evaluation from a dirty tree, and record HEAD plus the hash of every file a verdict depends on.
