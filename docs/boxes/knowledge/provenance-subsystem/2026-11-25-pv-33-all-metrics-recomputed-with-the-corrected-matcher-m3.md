---
kind: entry
status: settled
title: 'PV-33: All metrics recomputed with the corrected matcher — M3 falls 3x, M2 and M5 unmoved'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-33]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** All metrics recomputed with the corrected matcher — M3 falls 3x, M2 and M5 unmoved
**Detail:** Round 3 applied composition-aware matching only to the gate's patch-level target. Round 4 applied it to every metric over all 80 transcript sessions. M3 median 18.7% -> 6.2% (IDF-weighted 6.5%), a 3x reduction, with median 50% of previously-unsourced references recovered per session. M1-line RISES 48.3% -> 53.1% (more references resolve, so more sources count as used) and the exploratory bucket moves to 73.1%, further above the 60% kill. M1-ident is unmoved at 21.3%. CRITICALLY, M2 and M5 are unchanged: density median stays 2, sources-per-patch stays 21, clusters-per-patch stays 7. So the matcher correction does not rescue the presentation model or revive clustering — M2's kill and M5's marginality are robust to it. Per bucket M3 corrected: refactor 17.6%, greenfield 6.2%, exploratory 4.2%, bugfix 3.6%.
**Evidence:** round4.json
**Gated on:** -
