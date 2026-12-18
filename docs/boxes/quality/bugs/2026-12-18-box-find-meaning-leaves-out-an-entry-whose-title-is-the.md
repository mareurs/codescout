---
kind: entry
status: open
title: box find --meaning leaves out an entry whose title is the query, while search_by_description ranks it first
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
related:
- '2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an'
severity: low
status_since: 2026-12-18
unverified: reproduced by a triage agent on 2026-12-18, not re-run by the filer
---

**Symptom:** `codescout box quality/frictions find --meaning "<the exact title of 2026-12-15-box-promote-drops-the-source-s-own-field-values-when-the>" --limit 5` does not list that entry in its top 5. `search_by_description` over the same folder ranks it first.

**Cause (as read by the triage agent):** `ranked_entries` (`src/memory/intent/boxes.rs:1114`) calls `doc find` with `semantic:`, not the ranker that `search_by_description` uses. The keyless and multi-collection halves of the friction are fixed (`bef9d0334`, `4586a018c`).

**Fix shape:** M: rank `--meaning` with the same ranker as `search_by_description`, or add an exact-title boost.

**Friction:** [[2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an]] (its Now says "not reproduced"; it reproduces today).
