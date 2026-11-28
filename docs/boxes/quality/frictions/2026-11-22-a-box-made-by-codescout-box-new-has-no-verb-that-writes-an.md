---
kind: entry
status: fixed-verified
title: A box made by codescout box new has no verb that writes an entry until box core part 2 lands
closed: 2026-11-28
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 71d13fb6-69a1-4c81-a031-75bc3b531573
severity: low
status_since: 2026-11-28
tool: box
---

codescout box new worklog <key> made a stream box. codescout box <key> then showed own verbs: none and core verbs check find help list show. No verb writes an entry, so the box is read-only. The core write verbs (add, now, edit, close) come with box core part 2 (branch feat/box-core-part-2-20261121), not on experiments at 66f18e752. Workaround: codescout call doc with action create and collection <key>. Seen 2026-11-22 while dogfooding a local box for the identity E5-E8 work stream. Fix idea: box new prints the door call, or says the box is read-only until the core write verbs land.

## Evidence (auto)

- row 404415 · references · - · 2026-11-22 10:33:31.741 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 404375 · read_file · il1_read_overlaps_symbol · 2026-11-22 10:33:00.625 · source range overlaps named symbol(s): 'SCHEMA_VERSION', 'DERIVED_CATALOG_REL', 'derived_catalog_in' and 6 more — hint: Use symbols(name='SCHEMA_VERSION', include_body=true) to read the body directly.
- row 404368 · grep · param_not_applied · 2026-11-22 10:32:57.174 · 'output_mode' is not a parameter of grep — 'files_with_matches' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" 
- row 404290 · references · missing_required_param · 2026-11-22 10:32:33.306 · missing 'symbol' parameter — hint: Name the symbol, e.g. symbol="MyStruct/my_method" for a method or symbol="my_fn" for a free function. Run symbols(name="...") first if you need the exact name-path.

## Closed

Box core part 2 merged in 2ebba0eff (2026-11-22, ancestor of HEAD). Every box now has add, now, edit, close, promote and end. `codescout box runtime/context-migration` (a stream box) lists them at HEAD.
