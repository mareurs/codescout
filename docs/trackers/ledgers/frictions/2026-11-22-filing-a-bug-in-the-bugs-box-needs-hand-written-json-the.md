---
kind: entry
status: inbox
title: 'filing a bug in the bugs box needs hand-written JSON: the readme names an add verb that part 2 has not merged'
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

- row 403594 · call:doc · - · 2026-11-22 10:14:40.423 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 403578 · run_command · - · 2026-11-22 10:13:50.080 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"action\":\"find\",\"filter\":{\"rel_p — hint: Put the body after the command with
- row 403574 · edit_file · - · 2026-11-22 10:13:39.477 · heading, action, frontmatter and heading-addressed edits[] apply to markdown files only — hint: For non-markdown files use old_string/new_string, insert, or replace_all.
- row 403570 · edit_file · - · 2026-11-22 10:13:29.491 · heading, action, frontmatter and heading-addressed edits[] apply to markdown files only — hint: For non-markdown files use old_string/new_string, insert, or replace_all.
- row 403528 · call:box bugs/import · - · 2026-11-22 10:12:46.209 · exit code 2: NOT DONE — a live entry already has this title: <project>/docs/trackers/ledgers/bugs/2026-11-22-memory-action-delete-answers-ok-for-a-topic-only-the-project.md; d
