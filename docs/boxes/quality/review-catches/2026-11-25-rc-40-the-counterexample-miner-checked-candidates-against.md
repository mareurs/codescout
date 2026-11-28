---
kind: entry
status: promoted
title: 'RC-40: The counterexample miner checked candidates against the frozen folds only, never against each other across'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-40
**Author:** 571eb3d6
**Bug:** [[2026-09-26-codex-counterexample-cross-fold-gap]]
**Cluster:** cluster/guard-narrower-than-its-name
**Date:** 2026-09-26
**Fix:** 96b52f0c (patch-id ee65c6ff9f755e52e96d05b51b2db8efada7aef8)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/new-vs-new-overlap.md (2026-09-26, extended 2026-09-28, not in git)
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-stage1-review.md
**Title:** The counterexample miner checked candidates against the frozen folds only, never against each other across folds

### RC-40 — The counterexample miner checked candidates against the frozen folds only, never against each other across folds

**Missed:** 64 cross-fold shingles touched 28 eligible paragraphs, and the 8 tests stayed green with every shingle check disabled.
**Found by:** the real `--count-only` pool, plus a mutation that disabled shingles and survived.
**Lesson:** compare new items with each other across folds, and test that the filters fail when switched off. Already promoted: the Snow Pheasant's `new-vs-new-overlap` memory.
