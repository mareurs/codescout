---
kind: entry
status: promoted
title: 'RC-28: Seed sampling and the pilot were not reproducibly fixed, and the pilot''s ''22 pairs'' contradicted five seeds'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-28
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** Seed sampling and the pilot were not reproducibly fixed, and the pilot's '22 pairs' contradicted five seeds per call
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-28 — Seed sampling and the pilot were not reproducibly fixed, and the pilot's '22 pairs' contradicted five seeds per call

**Missed:** an RNG seed with no ordered population, algorithm or parser admits several datasets. 22 calls at five seeds each yield 110 pairs, not 22.
**Found by:** reading the sampling clauses.
**Lesson:** a seed alone does not fix a sample. Commit a deterministic extractor and an ordered manifest first.
