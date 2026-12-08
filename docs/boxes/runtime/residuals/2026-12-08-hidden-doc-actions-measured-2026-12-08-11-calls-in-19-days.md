---
kind: entry
status: open
title: 'Hidden doc actions, measured 2026-12-08: 11 calls in 19 days after step 2, none refused for being hidden'
created: 2026-12-08
entry_kind: measurement
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

Measured 2026-12-08 with sqlite3 -readonly on .codescout/usage.db (this project), called_at in UTC, tool_name `doc` (MCP) or `call:doc` (door). Day 0: 2026-11-19 18:05 (the rebuild of 20:05 +0200 that advertises fewer `doc` actions). Actions counted: the six of `DOC_HIDDEN` in `src/librarian/advertised.rs` today (state_at, rekey_prefix, link, graph, event_list, augment). The entry asked for nine; I do not know which three left the list since, so they are not counted.

| | 14 days before day 0 | 19 days after day 0 |
|---|---|---|
| calls to the six actions | 13 (augment 3, event_list 7, graph 1, link 2), 13 succeeded | 11 (event_list 5, augment 2, state_at 2, graph 2, link 0, rekey_prefix 0), 6 succeeded |
| calls a day | 0.93 | 0.58 |
| of all `doc` and `call:doc` rows | | 18,168 rows after day 0, 11 of them (0.06%) to a hidden action |

The 5 failures: 1 is a probe a session made on purpose (augment with id 5, 2026-11-20 06:32, the wrong-type call named in the residual on door writes); 3 are one episode (2026-11-22 12:03:00, within 0.1 s: key `conventions` is not catalogued; event_list once, state_at twice); 1 is `graph` without `depth` (2026-11-20 06:43, "requires 'id': missing field `depth`"). No call was refused because its action is not advertised: the hidden actions stay callable.

Reading: the rule of step 2 holds on this data. The one failure that can follow from hiding is the `graph` call without `depth`: the advertised schema no longer lists `depth`, and the callable one requires it.

What this cannot see: a model that never learns an action exists does not call it, so a low count is not proof that the action was not needed. I did not count how many root sessions started after day 0, so sessions that still held the old action list dilute the "after" column. Rows with no `input_json` after day 0: 0.
