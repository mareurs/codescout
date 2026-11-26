---
kind: entry
status: inbox
title: The frictions box refuses severity medium while the bugs box lists severity medium, so the natural value is refused and costs a second call
tags:
- box
- vocabulary
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: box frictions note
---

**What happened:** `codescout box frictions note` with `"severity":"medium"` was refused with `NOT DONE: severity must be one of: low, med, high`. The bugs box prints entries as `... · medium`, and the readme of the frictions box did not tell me the short form before the call. The refusal wrote nothing and I repeated the call with `med` (two calls instead of one; the first call of a pair of filings had already succeeded, so only one of the two was lost).

**Why it matters:** an agent files both kinds in one session and carries the vocabulary of one box to the other. The verb knows what the agent meant (`medium`) and could accept it and say so in one line, as the readme rule on lenient verbs asks.

**Worth keeping:** one severity vocabulary for all boxes, or an accepted alias.

## Evidence (auto)

- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r
