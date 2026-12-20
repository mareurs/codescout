---
kind: entry
status: fixed-verified
title: 'edit_file edits arrives as a string whose first key lost its colon: [{"new_string">... (33 of 37 refusals)'
closed: 2026-12-20
created: 2026-11-28
entry_kind: friction
friction_kind: other
log:
- '2026-11-28 inbox created codescout:74b857c4-d809-420d-b1d1-0a30928138a6'
- '2026-12-20 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 74b857c4-d809-420d-b1d1-0a30928138a6
severity: low
status_since: 2026-12-20
tool: edit_file
---

**What happened:** `edit_file` refuses `edits` with "edits could not be read as an array of edit objects: it is a string that is not valid JSON (expected `:` at line 1 column 15)". 37 rows in `.codescout/usage.db` from 2026-11-09 to 2026-11-28 (26 sessions, 1 to 4 a day, still firing on 11-28). In 33 of the 37 the string starts with `[{"new_string">` or `[{"old_string">` (bytes `22 3E` after the key): every `": "` after `old_string` or `new_string` became `>`, and the value text follows with no opening quote. Replacing `"old_string">` and `"new_string">` by the original `": "` makes 23 of the 37 parse to an array of objects (checked on the stored `input_json` strings). The other 14 have more damage (raw newlines, bad escapes, cut-off strings, other key shapes). 4 rows have other shapes.

**What the user said:** User didn't comment; observed by the model.

**Repro:** `edit_file` with `edits` sent as a string `[{"new_string">text", "old_string": "x"}]`. Each hit costs one retry. The hint tells the agent to send an array, but the agent already did: the damage is inside the string.

**Evidence:** `sqlite3 .codescout/usage.db "SELECT substr(json_extract(input_json,'$.edits'),1,16), count(*) FROM tool_calls WHERE tool_name='edit_file' AND error_msg LIKE 'edits could not be read%' GROUP BY 1"`. A repair with one correct reading fits the ADR "A tool repairs an input with one correct reading, runs it, and notes the correction": turn the first `">` after `new_string` or `old_string` into `": "`, accept only a result that parses to an array of edit objects, say so in one line. Not done. Where the damage starts (the client's parameter encoding, not codescout) is not verified.

## Now

The separator repair from `9f912bdd9` now also preserves literal line feeds in complete `old_string`/`new_string` replacements. The success response reports the repair. The multiline parser requires an array of objects with both string fields and rejects duplicate or unknown keys.

Replaying the input shapes from [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]] yielded three recoverable batches and three still-invalid strings. The MCP probe verified the exact output text and that a duplicate-key batch wrote nothing. `scripts/gate.sh --check` passed. Fix `5cd889eaa` (patch-id `3c71c4979f354e3bde65ed3d0ed9151eb53aaef5`).

Checked 2026-12-20 (build `87eabbbfa`, which holds `9f912bdd9` and `5cd889eaa`): I sent `edits` as the damaged string `[{"new_string">gamma", "old_string": "alpha"}]` through the Claude Code client to a probe file. The edit applied (`alpha` became `gamma`), and the answer had no `corrections` field, though `src/tools/edit_file/mod.rs:1233` sets one when the repair runs and the test at `src/tools/edit_file/tests.rs:6405` asserts it. So this client most probably parsed the string itself before codescout saw it, and the probe cannot show the server-side repair. It also bears on the open question of this entry, where the damage starts: in this client a damaged string of that shape did not reach the server as a string. Not closed: the fix rests on the MCP probe and the gate run recorded above.

## Closed

Verified fixed at HEAD c1592d562, 2026-12-20, by a read-only check of the code (no test was run). repair_collapsed_edit_separators (src/tools/edit_file/mod.rs:1420, called at :976) reads an edits string whose keys lost their colon; tests in src/tools/edit_file/tests.rs cover the repair, line feeds, duplicate keys (nothing written) and a truncated string (still refused). Residual: the plain separator repair sets no corrections note (the note fires on the line-feed path only), so the success response does not always report the repair; 3 of 6 replayed damaged shapes still refuse; where the damage starts (client or server) is not shown, the 2026-12-20 probe never reached the server repair.
