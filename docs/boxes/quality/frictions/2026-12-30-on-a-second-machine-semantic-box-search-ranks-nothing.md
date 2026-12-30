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
