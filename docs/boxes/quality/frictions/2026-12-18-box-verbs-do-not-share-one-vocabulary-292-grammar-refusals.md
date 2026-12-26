---
kind: entry
status: fixed-verified
title: 'box verbs do not share one vocabulary: 292 grammar refusals in 7 days across 22 projects (kind, --text form, keys, verbs, flags, status words)'
tags:
- box-skill
closed: 2026-12-26
created: 2026-12-18
entry_kind: friction
fr: FR-19
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 inbox -> open codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 edited:fr codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-26 open -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: med
status_since: 2026-12-26
tool: box
---

## FR-19 — box verbs do not share one vocabulary: 292 grammar refusals in 7 days across 22 projects (kind, --text form, keys, verbs, flags, status words)

An agent learns the form of one box verb and carries it to the next. Each verb refuses a word another verb takes: `add` takes `--text body -` and `frictions note` takes `--body "<text>"`, but `close` wants `--text reason -`; a ledger `add` and `promote` want `--kind` where the agent was taught none; a status word of one collection (`done`, `wontfix`) is refused by another; `done` is a status, not a verb. Every refusal names the fix, so each costs about one call; the cost is the count.

**Query:** for each project root a usage report lists (22), on `<root>/.codescout/usage.db`, table `tool_calls`: `tool_name='call:box'`, `error_msg` not null, `input_json not like '%live probe of%'`, classed by `error_msg`: kind-missing (`no entry kind was given`), text-form (`needs a field and a source` or `not the field`), not-a-key (`is not a key of`), no-such-verb (`has no verb` or `is not a verb of`), not-a-flag (`is not a flag of`), status-word (`is not a status that box`). Count rows and distinct `cc_session_id` per class and project, summed.

**Window:** 2026-12-11 10:00 to 2026-12-18 10:00 UTC (`called_at`).

**Corpus:** 119,236 `call:box` rows in 22 projects of one machine (all callers); 2,765 failed, of which 292 fall in the six grammar classes (10.6% of box failures, 0.24% of box calls):

| class | calls | sessions (summed per project) |
|---|---|---|
| text-form | 119 | 53 |
| no-such-verb | 47 | 35 |
| status-word | 39 | 23 |
| not-a-key | 33 | 21 |
| kind-missing | 29 | 15 |
| not-a-flag | 25 | 18 |

**Recovery sample:** 8 random grammar refusals in one project's usage.db, each with the next `call:box` of the same session on the same key:
- `<collection> close`: `done` is not a status → next `close` succeeded after 2 s.
- `<collection> close`: `wontfix` is not a status → next `close` also failed (a batch sent at once; same wrong word).
- `scratch close`: not the field `body` → next call was a parallel `scratch add`, not a recovery (0 s).
- `<collection> add`: `revisit_by` is not a key of an entry → next `add` succeeded after 3 s.
- `runtime/runtime add`: no entry kind was given → next `add` succeeded after 13 s.
- `scratch close`: `--text` needs a field and a source → next call a parallel `scratch add` (0 s).
- `runtime/runtime add`: no entry kind was given → next call a `find` (0 s).
- `<collection> close`: `--text` needs a field and a source → next `close` succeeded after 5 s.
Recovery is fast where the agent retries alone; a batch repeats the same wrong word on every item.

**Members (one case each, same cause):** 2026-12-16-box-add-the-root-ledger-needs-kind-but-the-project-rule-says, 2026-12-16-box-entry-key-for-a-live-sessions-picture-entry-says-no, 2026-12-18-box-close-refuses-text-body-the-field-add-takes-is-body-the, 2026-12-18-box-close-status-is-missing-refusal-does-not-say-the-status, 2026-12-18-box-coll-done-entry-is-refused-with-has-no-verb-done-and-a, 2026-12-18-box-edit-text-body-is-refused-body-is-not-a-key-of-edit, 2026-12-18-box-promote-refuses-with-no-entry-kind-was-given-when-the, 2026-12-18-box-scratch-add-close-21-refusals-in-3-days-pass-the-text.

**Suggested direction (one way):** ADR 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it: each verb accepts the forms the other verbs teach when the intent is unambiguous (one free-text field; a declared kind when the target has one; a status alias) and says what it took in a `note:` line. Re-measure the six classes over 7 days after the change with this query.

## Now

Built on `experiments` (local, not pushed) in the merge `7ad7148e4`; the release binary was rebuilt with `cargo rb` on 2026-12-19. Seven repairs, each answers the call and prints one `note:` line: one `--text` reader for every verb (a lone `-` or literal is the one field; a lone field name, existing file, JSON object or `@path` is refused), `close` JSON `body` read as `reason`, declared fields and `revisit_*` at the top level of an `edit`/`add` object moved under `fields`, the readme key `status_aliases`, a status or alias read by `close`/`edit --status`, a status word / entry key / read word / `readme` typed as the verb (scratch included), and `promote` taking the source kind. The ADR "Still refused, and why" paragraph was rewritten to match.

**Re-measure on 2026-12-26** (7 days of binary use) via `python3 scripts/measure_box_refusals.py --mode fr19 --since '2026-12-19 08:48:41' --redact-private` (`6d6b06ddd98735c7c5f485cc70f1ad7e8eb6ceb6`, patch-id `28e2b41beefff82d9cb9f67de70aace3f02725e4`; `2026-12-19 08:48:41` UTC is the first `usage.db` row recorded by the `7ad7148e4` binary), which filters interactive agent sessions via the explicit `AGENT_DOOR_CLIENTS` allowlist (`cc_session_id` non-empty, no `input_json.caller`, `client_name` in `{NULL, 'door', 'door:claude-code', 'door:codex', 'door:agy'}`, excluding live-probe rows; `--all-callers` reproduces the raw all-callers query alongside the excluded poller counts), includes the two new text-form refusal strings (`has no source`, `could be a file or the text itself`), classifies `output_json.notes` grammar repairs separately from informational `find`/`edit` notes, and checks MCP `memory(box=...)` status-word refusals. Compare the six classes with the 292 of the first week (text form 119, no such verb 47, status word 39, not a key 33, kind missing 29, not a flag 25). Expected to fall: text form, status word (26 of 39 came from one collection that now declares `status_aliases`), no such verb, not a key, kind missing for `promote`. Expected unchanged by design: not a flag (25), a kind-less `add` in a ledger of several kinds.

**Known gap:** the MCP route `memory(box=...)` does not read a status alias; only the CLI verbs do.

## Closed

Re-measured on 2026-12-26 (7-day window `2026-12-19 08:48:41 .. now` UTC, build 7ad7148e4..12361e5cb) via `python3 scripts/measure_box_refusals.py --mode fr19 --since '2026-12-19 08:48:41' --redact-private` (and `--all-callers`):
- Grammar refusals fell from 292 (119,236 calls, 0.24% of calls, 10.6% of failures) to 92 across 1,094,506 all-caller calls (0.0084% of calls, 2.11% of failures; 32,835 interactive agent calls, 0.28% of calls): text-form 119 -> 10, status-word 39 -> 8, not-a-key 33 -> 9, kind-missing 29 -> 12, not-a-flag 25 -> 17, no-such-verb 47 -> 36.
- Repairs succeeded on 142 interactive agent calls (153 notes: verb_or_alias 83, text_form 33, flag_leniency 14, field_key 11, default_kind 8, status_alias 4).
- MCP `memory(box=...)` recorded 20 calls with 0 status-word refusals; gap accepted per decision rule.
