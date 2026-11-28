---
kind: entry
status: promoted
title: 'RC-9: Score A accepted rows files missing whole case/side texts and reported zero incomplete groups'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-9
**Author:** 571eb3d6
**Bug:** [[2026-09-24-codex-phase1-missing-case-groups]]
**Cluster:** cluster/capped-result-presented-as-complete
**Date:** 2026-09-24
**Fix:** 138bdb60 (patch-id a9a38c62218952de6ad091a08a9fb2ff318af434)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** Score A accepted rows files missing whole case/side texts and reported zero incomplete groups
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A missing judgment is not a NO

### RC-9 — Score A accepted rows files missing whole case/side texts and reported zero incomplete groups

**Missed:** after [[2026-11-25-rc-1-score-a-accepted-incomplete-rule-sweeps-and-scored-a:RC-1]]'s fix, `report_corpus` still checked only the groups present, never the corpus's expected list of texts. An empty file returned 0.
**Found by:** running the extracted function on an empty input and on a single complete text.
**Lesson:** check the expected set of groups, not only the rule grid of the groups that are present.
