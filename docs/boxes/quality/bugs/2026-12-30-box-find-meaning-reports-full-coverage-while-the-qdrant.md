---
kind: entry
status: fixed
title: 'box find --meaning reports full coverage while the Qdrant collection holds almost no vectors: the markers outlive the points'
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> fixed codescout:8918c059-e91a-4aa0-9ca7-71947595239b'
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

## Closed

Fixed in 30503045e (review follow-up 60b5d31c6) on the branch `derived-vector-marker-drift` (not in an installed binary).

**Root cause:** a vector is stored before its marker, so a marker always had a vector when it was written. Nothing checked later that the store still had it. The sync removed vectors without a marker, but never markers without a vector.

**Sync** (`embed_with_lock`): the one listing of the store's ids that each run already made for the stale vectors now comes first. The markers with no vector are forgotten, so a plain `reindex` or an automatic sync embeds those chunks again and keeps the vectors that are there. `reembed: true` is not needed. The ids decide, not the counts, so an unmarked vector does not hide a lost one. A store that cannot be listed keeps its markers, and the report names the failure.

**Read** (`semantic_page_under`): `DerivedVectorStore::count` is compared with the number of markers. The difference is taken off `semantic_coverage.embedded`, and `semantic_store_empty_hint` now fires for a partial loss too and names the plain reindex. At 0 vectors the coverage is 0, so `box find --meaning` ranks by words.

**Limit:** a read compares two totals. A store that lost as many vectors as it holds unmarked ones (an older store of the same checkout) reads as whole until the next sync.

**Tests:** `an_emptied_store_is_filled_again_without_reembed`, `a_store_that_lost_some_vectors_gets_only_those_again`, `a_run_lists_the_store_once`, `a_failed_listing_keeps_the_markers_and_is_named`, `a_failed_listing_is_not_taken_for_the_cause_of_a_stopped_embed`, `an_emptied_store_with_surviving_markers_covers_nothing_and_names_the_reindex`, `a_store_that_lost_most_vectors_does_not_claim_full_coverage`, `the_loss_is_counted_over_every_marker_and_an_unmarked_vector_is_none`, `an_umbrella_page_names_the_loss_of_one_member`, `count_is_the_number_of_vectors_whatever_the_markers`.

**Checked:** the targeted tests pass with the default set plus `local-embed`, with `--no-default-features`, and with `server-stack`. The last run includes the ignored round trip against a live Qdrant, which now asserts `count`. The gate does not compile `server-stack`, and the released binary has it. Not checked: a real moved checkout with an installed binary.
