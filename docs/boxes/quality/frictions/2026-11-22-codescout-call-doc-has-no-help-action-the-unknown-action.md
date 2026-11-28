---
kind: entry
status: fixed-verified
title: 'codescout call doc has no help action: the unknown-action refusal lists the actions but a session cannot read their parameters from the CLI'
closed: 2026-11-28
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-11-28
tool: doc
---

## Evidence (auto)

- row 406352 · run_command · - · 2026-11-22 11:21:09.466 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 406170 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:12:26.157 · source range overlaps named symbol(s): 'LibrarianEnv' — hint: Use symbols(name='LibrarianEnv', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 406144 · call:doc · - · 2026-11-22 11:11:56.173 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 406116 · call:py close_bug.py · - · 2026-11-22 11:11:29.021 · exit code 1: File "<path>", line 11, in <module> | r = codescout.doc.upd
- row 406104 · call:doc · unknown_enum_value · 2026-11-22 11:11:20.888 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis

## Closed

b0383d584 added `codescout call <tool> help [<action>]` (src/cli/call.rs help_outcome/json_help), which lists a tool's actions and one action's parameters.
