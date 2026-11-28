---
kind: entry
status: fixed-verified
title: A box verb of the root kind (repoint) had no way through codescout box, so the first dogfood of closing a bug needed codescout py by path; fixed in 7492eb556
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
tool: box
---

## Evidence (auto)

- row 406763 · call:box · - · 2026-11-22 11:38:38.107 · exit code 2: NOT DONE — `moves` must be a JSON object that maps a name to a name, and not empty
- row 406762 · call:py repoint.py · - · 2026-11-22 11:38:38.101 · exit code 2
- row 406352 · run_command · - · 2026-11-22 11:21:09.466 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 406170 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:12:26.157 · source range overlaps named symbol(s): 'LibrarianEnv' — hint: Use symbols(name='LibrarianEnv', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 406144 · call:doc · - · 2026-11-22 11:11:56.173 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one

## Closed

Fixed in 7492eb556 (2026-11-22): `codescout box <verb>` runs the root script .codescout/box/scripts/<verb>.py when no box has that key (src/cli/boxes/mod.rs).
