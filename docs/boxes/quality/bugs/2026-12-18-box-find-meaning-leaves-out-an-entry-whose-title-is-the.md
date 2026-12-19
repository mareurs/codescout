---
kind: entry
status: fixed
title: box find --meaning leaves out an entry whose title is the query, while search_by_description ranks it first
closed: 2026-12-19
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 open -> fixed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
related:
- '2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an'
severity: low
status_since: 2026-12-19
unverified: reproduced by a triage agent on 2026-12-18, not re-run by the filer
---

**Symptom:** `codescout box quality/frictions find --meaning "<the exact title of 2026-12-15-box-promote-drops-the-source-s-own-field-values-when-the>" --limit 5` does not list that entry in its top 5. `search_by_description` over the same folder ranks it first.

**Cause (as read by the triage agent):** `ranked_entries` (`src/memory/intent/boxes.rs:1114`) calls `doc find` with `semantic:`, not the ranker that `search_by_description` uses. The keyless and multi-collection halves of the friction are fixed (`bef9d0334`, `4586a018c`).

**Fix shape:** M: rank `--meaning` with the same ranker as `search_by_description`, or add an exact-title boost.

**Friction:** [[2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an]] (its Now says "not reproduced"; it reproduces today).

**Cause, verified 2026-12-19 (the triage reading above is wrong):** `--meaning` does rank with the same index as `search_by_description`. The entry was left out because its chunks had no vector from the current embedding model (the page footer said "1898 of 57106 chunks have none, so this page either leaves them out or ranks them by a vector an earlier embedding model made"). The entry was edited and closed on 2026-12-18, so its chunks were among them. `codescout call librarian '{"action":"reindex","scope":"project"}'` embedded 1622 chunks; the same `find --meaning "<exact title>" --limit 5` then ranks the entry first. `search_by_description` found it earlier because it fuses a keyword rank with the vector rank.

**What stays open:** a page that leaves out chunks without a vector says so in a footer line at the end, after the rows, and the agent that reads the top 5 does not read it. Fix shape (M): when the page leaves out chunks, `--meaning` fuses the keyword rank for them, or embeds the entries it is about to rank, or puts the warning before the rows.

## Closed

Fixed in the merge 9f2adc39e (commits: the fusion and its test update). Where the store lacks vectors, ranked_entries fuses a title-word overlap rank with the vector order, so an entry whose title is the query is no longer left out. Checked by the unit test an_exact_title_enters_a_page_that_the_store_left_it_out_of; a check with the real binary is inconclusive, because the index re-embedded before the query ran (the cause itself was verified on 2026-12-19: reindex made the entry rank first).
