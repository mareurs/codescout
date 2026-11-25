---
kind: entry
status: inbox
title: '`memory(action="close")` on a box entry wants the entry title, but `box frictions list` prints the entry key, and the nearest-title list it returns holds unrelated titles'
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:9052a7f8-b1d8-425a-ab8b-066e65511c27'
session: 9052a7f8-b1d8-425a-ab8b-066e65511c27
severity: low
status_since: 2026-11-21
tool: memory
---

**What happened:** `codescout box frictions list` prints one line per entry that starts with the key (the file stem, for example `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a`). `memory(box="frictions", action="close")` was called with that key. It refused: ``box `frictions` has no live entry titled `<key>`; nearest live titles: ...``. The refusal wants the full title. The titles it offered as nearest (`106 of 254 unrecovered failure windows ...`, `A rename of a Python method ...`, `A subagent ...`) have no word in common with the key that was passed.

**Expected:** The key that `list` prints is the handle the reader has. The call should accept it, or the refusal should say that a title is needed and print the title of the entry whose key matches.

**Cost:** One failed call, then a second call with the exact title copied from the entry file.

**Repro:** `codescout box frictions list --status open`, then `memory` with `box="frictions"`, `action="close"` and the first column of one line as the entry name.

## Evidence (auto)

- row 393481 · grep · param_not_applied · 2026-11-21 14:23:31.821 · 'output_mode' is not a parameter of grep — 'files' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" returns the m
- row 393480 · grep · param_not_applied · 2026-11-21 14:23:31.287 · 'output_mode' is not a parameter of grep — 'files' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" returns the m
- row 393473 · read_file · il1_read_overlaps_symbol · 2026-11-21 14:22:55.559 · source range overlaps named symbol(s): 'list' — hint: Use symbols(name='list', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 393326 · memory · - · 2026-11-21 14:16:54.274 · box `frictions` has no live entry titled `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a`; nearest live titles: 106 of 254 unrecovered failure windows in 3 days start with a nativ
- row 393120 · run_command · buffer_ref_expired · 2026-11-21 14:04:30.684 · background job ref not found: @bg_00000053 — hint: Buffer refs expire when the session resets. Re-run the original command to get a fresh handle. To MENTION @bg_00000053 literally instead of resolving
