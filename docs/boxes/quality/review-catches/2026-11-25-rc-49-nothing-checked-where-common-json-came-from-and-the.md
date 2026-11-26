---
kind: entry
status: promoted
title: 'RC-49: Nothing checked where common.json came from, and the summary never checked the nine results agree'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-49
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** Nothing checked where common.json came from, and the summary never checked the nine results agree
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Compare arms only on the surface they share

### RC-49 — Nothing checked where common.json came from, and the summary never checked the nine results agree

**Missed:** any `--common` file was accepted, and the summary read gate-ability from the first result only.
**Found by:** reading the inputs' provenance.
**Lesson:** check a derived input against its derivation (nine runs, their intersection), and check that results being pooled share it.
