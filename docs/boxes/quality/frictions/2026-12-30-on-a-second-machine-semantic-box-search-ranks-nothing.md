---
kind: entry
status: inbox
title: 'On a second machine, semantic box search ranks nothing: markers say embedded, the vector store holds no vectors'
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:272998ed-db43-4127-baae-e9e439a9071e'
session: 272998ed-db43-4127-baae-e9e439a9071e
severity: low
status_since: 2026-12-30
tool: semantic_search
---

Seen 2026-12-30, one time, on the machine the checkout had just moved to: 'codescout box find --meaning <query>' returned 0 entries and said the derived vector store returned no vector, although its markers record 58296 of 58297 chunks as embedded. A semantic box search worked the day before on the first machine. The answer names the repair (librarian reindex, scope project, reembed true); a plain reindex trusts the markers and embeds nothing. Not run. Not verified: that the move copied the markers without the store.

## Resolution

Fixed in the code, 30503045e on the branch `derived-vector-marker-drift`; the entry stays `inbox` until an installed release binary shows it. A plain `librarian(action="reindex", scope="project")`, or the automatic sync after a write, now forgets the markers whose vector the store does not hold and embeds only those chunks. Until then the coverage counts the lost vectors as missing, and `box find --meaning` ranks by words when the store is empty. Root cause and tests: [[2026-12-30-box-find-meaning-reports-full-coverage-while-the-qdrant]].

To verify live: move a checkout (or delete its `derived_chunks_…` collection), run `codescout box find --meaning <query>`, then a plain reindex, then the same query.
