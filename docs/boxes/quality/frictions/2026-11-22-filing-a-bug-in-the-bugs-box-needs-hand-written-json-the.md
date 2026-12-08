---
kind: entry
status: fixed-verified
title: 'filing a bug in the bugs box needs hand-written JSON: the readme names an add verb that part 2 has not merged'
closed: 2026-12-08
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-08 inbox -> fixed-verified codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-12-08
tool: doc
---

## Evidence (auto)

- row 403594 · call:doc · - · 2026-11-22 10:14:40.423 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 403578 · run_command · - · 2026-11-22 10:13:50.080 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"action\":\"find\",\"filter\":{\"rel_p — hint: Put the body after the command with
- row 403574 · edit_file · - · 2026-11-22 10:13:39.477 · heading, action, frontmatter and heading-addressed edits[] apply to markdown files only — hint: For non-markdown files use old_string/new_string, insert, or replace_all.
- row 403570 · edit_file · - · 2026-11-22 10:13:29.491 · heading, action, frontmatter and heading-addressed edits[] apply to markdown files only — hint: For non-markdown files use old_string/new_string, insert, or replace_all.
- row 403528 · call:box bugs/import · - · 2026-11-22 10:12:46.209 · exit code 2: NOT DONE — a live entry already has this title: <project>/docs/boxes/quality/bugs/2026-11-22-memory-action-delete-answers-ok-for-a-topic-only-the-project.md; d

## Closed

Verified 2026-12-08: `codescout box quality/bugs add [--title T] [--kind K] [--status S] [--<field> V]... [--text FIELD SOURCE]` exists, so no hand-written JSON is needed. The fixing commit was not identified. Reopen with the failing output if it returns.
