---
kind: entry
status: inbox
title: 'Closing a bugs-box entry takes a hand-made script: patch-id by hand, status plus whole-body rewrite through doc update, the Fix and Resume prose edited by regex; no close verb until box core part 2'
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-11-22
tool: doc
---

## Evidence (auto)

- row 406352 · run_command · - · 2026-11-22 11:21:09.466 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 406170 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:12:26.157 · source range overlaps named symbol(s): 'LibrarianEnv' — hint: Use symbols(name='LibrarianEnv', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 406144 · call:doc · - · 2026-11-22 11:11:56.173 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 406116 · call:py close_bug.py · - · 2026-11-22 11:11:29.021 · exit code 1: File "<path>", line 11, in <module> | r = codescout.doc.upd
- row 406104 · call:doc · unknown_enum_value · 2026-11-22 11:11:20.888 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis
