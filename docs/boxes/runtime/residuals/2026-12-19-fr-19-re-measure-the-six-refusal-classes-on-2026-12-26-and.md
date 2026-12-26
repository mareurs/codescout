---
kind: entry
status: done
title: 'FR-19: re-measure the six refusal classes on 2026-12-26 and close the friction or keep it open'
closed: 2026-12-26
created: 2026-12-19
entry_kind: residual
log:
- '2026-12-19 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-26 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-26
---

Run on or after 2026-12-26 (7 days of use of the binary built 2026-12-19 from `experiments` 7ad7148e4; the data is meaningless earlier).

Query, method and baseline are on the friction `quality/frictions/2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals`: same 22 project roots, same `tool_calls` query on `<root>/.codescout/usage.db`, same six classes (kind missing, text form, not a key, no such verb, not a flag, status word), rows and distinct `cc_session_id` per class and project.

Two changes to the query:
1. Add the new refusal texts to the text-form class: `has no source` and `could be a file or the text itself`.
2. Count the repairs: `call:box` rows whose result carries a `note:` line.

Baseline (first week): 292 refusals = text form 119, no such verb 47, status word 39, not a key 33, kind missing 29, not a flag 25.

Expected to fall: text form, status word (26 of 39 came from one collection that now declares `status_aliases`), no such verb, not a key, kind missing for `promote`. Expected unchanged by design: not a flag (25), a kind-less `add` in a ledger of several kinds.

Known gap that will show in the numbers: the MCP route `memory(box=...)` does not read aliases (M-8), so status-word refusals through that route will not fall.

Decision rule for the MCP route (2026-12-20 reading: 15 `memory(box=...)` rows against 140,025 `call:box` rows in one root, none refused for a status word; the refusal lists the statuses `edit` can set, so it costs one turn): on 2026-12-26 count `tool_name=memory` rows with a `box` argument and an `is not a status that box` refusal over the same roots. If they appear in several roots, read `status_aliases` in the core (`box_set` and `box_close_with`, with `promote` and the tests that call them re-checked); otherwise close the point as accepted, and add no line to the tool description (every agent would pay for it).

## Now

Prepared on 2026-12-24 (`6d6b06ddd98735c7c5f485cc70f1ad7e8eb6ceb6`, patch-id `28e2b41beefff82d9cb9f67de70aace3f02725e4`): run `python3 scripts/measure_box_refusals.py --mode fr19 --since '2026-12-19 08:48:41' --redact-private` on or after 2026-12-26 (`2026-12-19 08:48:41` UTC is the first `usage.db` row recorded by the `7ad7148e4` binary, excluding pre-release Dec 19 rows). By default the script filters interactive agent sessions via the explicit `AGENT_DOOR_CLIENTS` allowlist (`cc_session_id` non-empty, no `input_json.caller`, `client_name` in `{NULL, 'door', 'door:claude-code', 'door:codex', 'door:agy'}`, excluding live-probe rows) and reports the isolated non-agent row totals alongside the six grammar classes, classified `output_json.notes` grammar repairs (excluding informational `find`/`edit` notes), and MCP `memory(box=...)` status-word refusals (`--all-callers` reproduces the unfiltered denominator for baseline comparison).

## Closed

Measured on 2026-12-26 via `python3 scripts/measure_box_refusals.py --mode fr19 --since '2026-12-19 08:48:41' --redact-private` (and `--all-callers`) over 53 projects (12/13 with counted `call:box` rows), 7 days of use of the 7ad7148e4+ binaries:
- Interactive agents (`agents_only=True`): 32,835 calls across 166 root sessions; 560 failed; 92 grammar refusals (16.43% of failed, 0.2802% of calls).
- All callers (`--all-callers`): 1,094,506 calls across 277 root sessions; 4,361 failed; 92 grammar refusals (2.11% of failed, 0.0084% of calls) — down from 292 (10.6% of failed, 0.24% of calls) on 119,236 calls in baseline (-68.5% absolute on ~9x volume).
- Per class (baseline -> post-FR-19): text-form 119 -> 10 (-91.6%), status-word 39 -> 8 (-79.5%), not-a-key 33 -> 9 (-72.7%), kind-missing 29 -> 12 (-58.6%), not-a-flag 25 -> 17 (-32.0%), no-such-verb 47 -> 36 (-23.4%).
- Automatic repairs (`output_json.notes`): 142 interactive calls / 153 repair notes (verb_or_alias: 83, text_form: 33, flag_leniency: 14, field_key: 11, default_kind: 8, status_alias: 4); 43,269 all-callers calls / 43,280 notes.
- MCP `memory(box=...)`: 20 calls, 0 status-word refusals across 0 projects -> per the decision rule, closed as accepted with no tool-description addition.
- Friction `quality/frictions/2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals` closed as `fixed-verified`.
