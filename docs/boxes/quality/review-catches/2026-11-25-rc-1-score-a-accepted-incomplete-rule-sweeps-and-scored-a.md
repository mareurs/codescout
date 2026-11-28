---
kind: entry
status: promoted
title: 'RC-1: Score A accepted incomplete rule sweeps and scored a partial group as a clean text'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-1
**Date:** 2026-09-24
**Reviewer:** Codex
**Author:** 571eb3d6
**Title:** Score A accepted incomplete rule sweeps and scored a partial group as a clean text
**Outcome:** fixed
**Fix:** 0fef5562 (patch-id 0668562a7669dcf3dac496c0d9137a5519328f0e)
**Bug:** [[2026-09-24-codex-phase1-partial-sweep-scoring]]
**Cluster:** cluster/capped-result-presented-as-complete
**Source:** docs/evals/rule-tell-scoring-2026-09-23.md
**Lesson home:** memory:eval-design
**Promotion:** promoted
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A missing judgment is not a NO

### RC-1 — Score A accepted incomplete rule sweeps and scored a partial group as a clean text

**Missed:** `report_corpus` in `scripts/phase1-span-selector.py` never checked that each (case, side) group held every registered rule exactly once. So one NO row scored as a clean negative text, and the report exited 0.
**Found by:** an offline probe of the extracted functions, fed a single synthetic NO row.
**Lesson:** validate membership and uniqueness before reporting a whole-corpus metric. A missing row is not a NO.
