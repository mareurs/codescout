---
kind: entry
status: open
title: 'edit_file edit_stale_match: 310 failures in 158 sessions (1.8% of edit_file calls), cause of the stale old_string not established'
created: 2026-12-16
entry_kind: bug
log:
- '2026-12-16 open created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
severity: low
status_since: 2026-12-16
unverified: 'why old_string differs from the file: never read, changed after the read, or a codescout write left unexpected bytes'
anchors:
- src/tools/edit_file/mod.rs sha256:177c6ce8301856f5248b0acbe3bc3827450e57f80f17cc8e34a62167f3ac80c2
---

## Summary

`edit_file` fails with `edit_stale_match` (`old_string not found`) 310 times in the 30-day window of `.codescout/usage.db`. That is 1.8% of 16,886 `edit_file` calls, across 158 sessions. It is the largest `edit_file` error family that the tool still emits (the next, `il2_structural_edit` with 471 rows, last appeared on 2026-11-26). The rate falls, but the cause is not established.

## Symptom

```
old_string not found in src/cli/boxes/mod.rs — hint: No exact or whitespace-normalized match. Copy the actual bytes shown (or from read_file) and retry.
```

Variant for a Markdown section edit:

```
body_edits[0]: old_string not found in section '(preamble)'. The text must match exactly (whitespace-sensitive). I looked, and nothing scored above 0.5 similarity.
```

## Reproduction

Measured, not reproduced. `git rev-parse HEAD` at filing: `3ea16e23dc26078210642118f0225ee23fd643ae`.

```sh
sqlite3 .codescout/usage.db "SELECT date(called_at), COUNT(*) FROM tool_calls WHERE err_family='edit_stale_match' GROUP BY 1 ORDER BY 1;"
```

## Root cause

Not established. `src/tools/edit_file/mod.rs:1253` (`perform_edit`) emits the message when neither an exact nor a whitespace-normalized match exists. The usage rows do not say why the `old_string` of the agent differed from the file. Three candidates, none verified: the agent wrote `old_string` from memory; another session or a hook changed the file after the agent read it; a codescout write left the file in a state the agent did not expect (see the open friction `2026-11-10-edit-acknowledgements-do-not-confirm-what-is-now-in-the-file`).

## Evidence

Weekly count (SQLite `%W`, Monday first; analysis of 2026-12-16): W46 100, W47 147, W48 32, W49 30, W50 10 (partial). Per day from 2026-11-26: 15, 25, 40, 13, then 0 to 12 per day, with 11 on 2026-12-13. The days 2026-11-26 to 2026-11-29 hold 93 of the 310 rows.

By tool: `edit_file` 310, `doc` 7, `call:doc` 2. Immediate-repeat rate 4.4% (14 of 317 rows of the family in `scripts/friction-probe.py`): agents recover on the next call.

Related and already filed: `2026-12-13-box-edit-and-box-reaffirm-leave-no-write-attribution-so-the` (one row of this family on 2026-12-13), `2026-11-26-editing-a-file-of-a-sibling-repository-needs-approve-write` (one row).

## Fix

None yet. First step: join each failing row to the previous `read_file` or `edit_*` call on the same path in the same session, and classify the 310 rows as "file changed since the read" or "never read".

## Tests added

None.

## Resume

Run the join above on `.codescout/usage.db`. If most rows are "never read", the remedy is the message, not the tool. If most are "changed since the read", name the writer.
