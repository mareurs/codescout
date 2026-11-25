---
kind: entry
status: fixed-verified
title: 'no verb of the adr box changes a field of an entry: edit takes only old and new, so revisit_by, confidence, source and title are fixed once filed'
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 inbox -> fixed-verified codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
session: 8ad21061-c9f3-4a3a-8d6a-8f7d4017da16
severity: low
status_since: 2026-11-23
tool: box edit
---

Same request as [[2026-11-22-box-edit-changes-the-body-only-so-a-wrong-field-of-an-entry]] and [[2026-11-22-no-box-verb-can-discharge-a-frontmatter-field-such-as]]; this entry is the one that carries the full text, the other two close with it.

Seen 2026-11-23 while closing the gate build-cache proposal. `codescout box adr edit <entry> {"fields":{"confidence":"medium"}}` and `... {"fields":{"revisit_by":"2026-12-14"}}` both end in `NOT DONE — `fields` is not a key of `edit`; the keys are: old, new`, and `--text confidence -` ends in the same refusal with `confidence`. The body of a decision in force can be edited (old/new worked), and `close` and `reaffirm` change status and anchors, but no verb changes a frontmatter field. Cases that need it in the adr box: a proposal whose revisit date must move (the date is only given at filing, and `close` drops it); a wrong `confidence` or `source` after filing; a `title` with a typo. Today the only way is a hand edit of the file, which skips the log line the verbs write. Same class as the general friction d71dc2b92470 (no box verb can discharge a frontmatter field such as unverified); this one adds the adr fields and that `add` does not take the JSON as @file either (`NOT DONE — unexpected argument(s): @<path>`). Wanted: an `edit` form that sets one declared field of the readme and writes the log line, or a `set <entry> <field> <value>` verb.

## Evidence (auto)

- row 423216 · call:box · - · 2026-11-23 07:25:30.134 · exit code 2: no verb "note" in the root box; core verbs: add check close decisions edit end find help list now promote reaffirm show supersede timeline; verbs of the box: measure repoint
- row 423213 · call:box adr/edit · - · 2026-11-23 07:25:25.009 · exit code 2: `fields` is not a key of `edit`; the keys are: old, new
- row 423212 · call:box adr/edit · - · 2026-11-23 07:25:24.973 · exit code 2: `confidence` is not a key of `edit`; the keys are: old, new
- row 423211 · call:box adr/edit · - · 2026-11-23 07:25:24.937 · exit code 2: `fields` is not a key of `edit`; the keys are: old, new
- row 423186 · run_command · - · 2026-11-23 07:07:03.620 · the heredoc `<<PY` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in s

## Closed

Fixed by 5f9f63a9e (box edit sets the title and the declared fields of an entry). Checked 2026-11-23: `codescout box adr edit <entry> {"fields":{"confidence":"low"}}` set the field, `{"fields":{"confidence":"medium"}}` set it back, and `git diff` of the entry was empty afterwards. The second half of this friction, that `add` does not take its JSON as @file, is fixed by 933b24ba5: `add`, `edit` and `supersede` read `@<path>`, pinned by the tests `add_takes_its_json_from_a_file_named_with_an_at_sign` and `edit_takes_its_json_from_a_file_named_with_an_at_sign`. The MCP route `memory(action="edit")` takes the same field form since a7621a18a. The log half of the request, that an edit of a field writes a log line, is done by 53b2dff7f: `update_entry` appends `<date> edited:<field> <actor>` for each changed `title`, `valid`, `revisit_by` and declared field (the line names the field, not the value). It is pinned by the tests `a_title_a_field_a_revisit_and_a_valid_each_add_one_edited_item` and `box_set_changes_a_declared_field_and_the_title_and_keeps_the_body`, and by the lean gate run; it was not run against a rebuilt binary. A binary built before 53b2dff7f refuses an entry that holds such a line (`BadLog`), so rebuild before editing a field in a repository other binaries read.
