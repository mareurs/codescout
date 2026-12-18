---
kind: entry
status: fixed-verified
title: 'doc(action="read") is refused with a list of fifteen actions and no twin: the agent guesses the verb of another tool'
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-18
tool: doc
---

**What happened:** found by scripts/friction-probe.py on 2026-12-17: `call:doc` rows 599888 (2026-12-14 10:15) and 608177 (2026-12-14 19:02) sent `{"action":"read",...}` and got `unknown action 'read' — expected one of: find, get, create, update, ...`. The agent meant `get`.

**Why it is not just a retry:** the answer lists fifteen actions and names none. The write guard relies on an unknown action being refused (test `an_unknown_action_is_told_apart_from_every_advertised_one_and_the_answer_lists_them`), so `read` is not made an alias.

**Fixed 2026-12-17:** branch `fix/friction-wave-8`, commit a7788f2d2, merged into experiments at ae5a0b73f. `unknown_action_error` names the twin when the schema holds it (`read`, `show`, `view`, `open`, `fetch` -> `get`; `search`, `list`, `query` -> `find`; `add`, `write` -> `create`; `edit` -> `update`; `remove` -> `delete`; `rename`, `mv` -> `move`): `unknown action 'read' — did you mean `get`? expected one of: ...`. Test: `an_unknown_action_with_a_known_twin_names_the_twin`. Not yet re-measured: count `call:doc` rows with an unknown-action error in a build that contains a7788f2d2, and the share that retry with the named twin.


## Evidence (auto)

- row 625212 · run_command · - · 2026-12-17 10:39:29.041 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 625158 · call:doc · unknown_enum_value · 2026-12-17 10:21:13.611 · unknown action 'read' — expected one of: find, get, create, update, move, delete, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment

## Closed

Replayed 2026-12-18 on the installed binary (target/release/codescout, built after merge ae5a0b73f): `codescout call doc '{"action":"read","id":"x"}'` answers `unknown action 'read' — did you mean `get`? expected one of: find, get, create, ...`. The guard still refuses `read`. Regression: an_unknown_action_with_a_known_twin_names_the_twin.
