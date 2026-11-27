---
kind: entry
status: fixed-verified
title: box add has no tags key, so tagging an entry costs a second call and the first one fails with a list of keys
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 7709ca50-4bd6-4cbc-8e55-c873bf6b95ba
severity: low
status_since: 2026-11-27
tool: box add
---

What happened: `codescout box <collection> add '{...,"tags":["probe"]}'` answered `NOT DONE: tags is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields, distinct_from`. The tag has to be set after the add with `codescout call doc '{"action":"update","id":...,"patch":{"tags":[...]}}'`, a second call that the box card does not mention.
Cost: 1 failed call per collection, 3 in this session, and a rule text that must say 'tag in a second call'.
Idea: accept `tags` in the add JSON, as `box list --tag` and `box find --tag` already read them.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed before this triage, by 6096ace97 (2026-11-27 02:06, fix(box): save tags when adding an entry). add accepts tags (an array of strings) and writes them in the new entry; ENTRY_KEYS lists tags (src/cli/boxes/write.rs:505); test core_add_writes_tags_in_the_new_entry in tests/cli_box.rs. I read the code and the commit; I did not run the binary. The other half of the idea, find --tag with no text, is another entry and is not changed.
