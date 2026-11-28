---
kind: entry
status: settled
title: 'PV-59: CONSTRAINT ON FUTURE WORK — repo-source reads IMPROVE under context pressure; do not cap them'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-59]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** CONSTRAINT ON FUTURE WORK — repo-source reads IMPROVE under context pressure; do not cap them
**Detail:** Recorded as a constraint precisely because it has no intervention attached and would otherwise not survive. Source-file utilisation RISES across context-size bands: 58.9 / 63.1 / 81.9 / 81.2 / **84.4%**, ending higher than symbol_lookup (72.3%) and search (71.6%). 'Large sessions waste context, so cap file reads' is a plausible future proposal and it is REFUTED IN ADVANCE for repo-source reads — they are the best-utilised category in the corpus and they get better as context gets scarcer. Any capping or granularity policy must exempt paths that resolve in the repo symbol index; the waste is entirely in external / non-source / generated content (7.7% utilisation in the top band, 79.5% of file_read tokens there).
**Evidence:** round13.json; [[provenance-subsystem-recovered-entries:PV-57]]
**Gated on:** -
