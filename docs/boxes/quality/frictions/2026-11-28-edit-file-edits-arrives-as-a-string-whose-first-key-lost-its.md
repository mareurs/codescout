---
kind: entry
status: inbox
title: 'edit_file edits arrives as a string whose first key lost its colon: [{"new_string">... (33 of 37 refusals)'
created: 2026-11-28
entry_kind: friction
friction_kind: other
log:
- '2026-11-28 inbox created codescout:74b857c4-d809-420d-b1d1-0a30928138a6'
session: 74b857c4-d809-420d-b1d1-0a30928138a6
severity: low
status_since: 2026-11-28
tool: edit_file
---

**What happened:** `edit_file` refuses `edits` with "edits could not be read as an array of edit objects: it is a string that is not valid JSON (expected `:` at line 1 column 15)". 37 rows in `.codescout/usage.db` from 2026-11-09 to 2026-11-28 (26 sessions, 1 to 4 a day, still firing on 11-28). In 33 of the 37 the string starts with `[{"new_string">` or `[{"old_string">` (bytes `22 3E` after the key): every `": "` after `old_string` or `new_string` became `>`, and the value text follows with no opening quote. Replacing `"old_string">` and `"new_string">` by the original `": "` makes 23 of the 37 parse to an array of objects (checked on the stored `input_json` strings). The other 14 have more damage (raw newlines, bad escapes, cut-off strings, other key shapes). 4 rows have other shapes.

**What the user said:** User didn't comment; observed by the model.

**Repro:** `edit_file` with `edits` sent as a string `[{"new_string">text", "old_string": "x"}]`. Each hit costs one retry. The hint tells the agent to send an array, but the agent already did: the damage is inside the string.

**Evidence:** `sqlite3 .codescout/usage.db "SELECT substr(json_extract(input_json,'$.edits'),1,16), count(*) FROM tool_calls WHERE tool_name='edit_file' AND error_msg LIKE 'edits could not be read%' GROUP BY 1"`. A repair with one correct reading fits the ADR "A tool repairs an input with one correct reading, runs it, and notes the correction": turn the first `">` after `new_string` or `old_string` into `": "`, accept only a result that parses to an array of edit objects, say so in one line. Not done. Where the damage starts (the client's parameter encoding, not codescout) is not verified.
