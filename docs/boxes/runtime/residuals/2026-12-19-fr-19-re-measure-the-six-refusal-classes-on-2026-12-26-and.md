---
kind: entry
status: open
title: 'FR-19: re-measure the six refusal classes on 2026-12-26 and close the friction or keep it open'
created: 2026-12-19
entry_kind: residual
log:
- '2026-12-19 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-19
---

Run on or after 2026-12-26 (7 days of use of the binary built 2026-12-19 from `experiments` 7ad7148e4; the data is meaningless earlier).

Query, method and baseline are on the friction `quality/frictions/2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals`: same 22 project roots, same `tool_calls` query on `<root>/.codescout/usage.db`, same six classes (kind missing, text form, not a key, no such verb, not a flag, status word), rows and distinct `cc_session_id` per class and project.

Two changes to the query:
1. Add the new refusal texts to the text-form class: `has no source` and `could be a file or the text itself`.
2. Count the repairs: `call:box` rows whose result carries a `note:` line.

Baseline (first week): 292 refusals = text form 119, no such verb 47, status word 39, not a key 33, kind missing 29, not a flag 25.

Expected to fall: text form, status word (26 of 39 came from one collection that now declares `status_aliases`), no such verb, not a key, kind missing for `promote`. Expected unchanged by design: not a flag (25), a kind-less `add` in a ledger of several kinds.

Known gap that will show in the numbers: the MCP route `memory(box=...)` does not read aliases (M-8), so status-word refusals through that route will not fall.
