---
kind: entry
status: open
title: 'box find --meaning reports full coverage while the Qdrant collection holds almost no vectors: the markers outlive the points'
claimed_by: 9bb52739
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-30
---

**Symptom (2026-12-30, build `fc5a08301`, Qdrant backend, a machine that got its checkouts from another one):** `codescout box find --meaning "S2 experiment anchored box entries arrive at the edit"`, almost the title of a live entry, does not rank that entry. 85 different queries returned 32 distinct entries in all their first 20 places.

**Verified:** the answer says `semantic_coverage {"embedded":58342,"chunks":58342}`. The table `marker` of `.codescout/derived.db.vectors` holds 58342 rows. An exact count of the collection `derived_chunks_codescout_…` gives 91 points. A second checkout has 4 points for 8491 markers. The 91 points are the chunks written since the move.

**First seen by another session the same day:** [[2026-12-30-on-a-second-machine-semantic-box-search-ranks-nothing]], when the store was still empty: 0 entries, with a hint that names the repair. The first chunks written after the move end that hint, because the store is no longer empty.

**Cause:** the coverage and the choice of what to embed read the markers only. The markers live in the checkout and came with it; the points live in the Qdrant volume and did not. So the store looks complete, nothing is embedded again, and no hint is shown.

**Why it matters:** this is the mirror of the related bug (sidecar missing, coverage 0, a hint and a fallback by words). Here the reader gets entries that have nothing to do with the query, with no sign of it.

**Repair by hand:** `codescout call librarian '{"action":"reindex","scope":"project","reembed":true}'`; checked the same day: 58350 of 58350 and 8491 of 8491 points, 0 errors, 999 s for the larger checkout, and the query above ranks its entry.

**Fix shape (not decided):** compare the marker count with the count of points when a sync starts (one cheap call), and drop the markers of the store when the points are far fewer.

## Relations

**Relates to:** [[2026-12-24-box-find-meaning-ranks-nothing-in-three-repositories-the]]
