---
kind: tracker
status: active
title: "Frictions — gates that fire often and teach (healthy, not frictions)"
tags:
  - frictions
  - healthy-gates
  - usage-stats
---

# Frictions — healthy gates

This tracker lists the gates that the friction ledger ([the frictions ledger](../../boxes/quality/frictions/readme.md)) judges healthy, so nobody re-litigates them. This file has no entry prefix, so you can edit it directly. Add a row when a re-measurement judges another gate.

These gates fire often and the agent recovers on the next call. Do not rank them by count (`2026-08-15-tool-usage-investigation:TU-7`). Counts are from `usage.db`, 2026-10-12 to 2026-11-10 UTC, re-counted where marked in the entry's detail file.

| Gate or family | Rows | Evidence that it teaches |
|---|---|---|
| `il2_structural_edit` (`edit_file` refuses a new `fn`/`def` body) | 255, 83 sessions | Next call: `edit_code` success 80, `edit_file` success 93, repeat error 16 |
| `replace_would_rename` (`edit_code` replace cannot rename) | 41, 25 sessions | The message names `edit_code(action="rename")`; 21 of 41 renamed, then replaced, within 3 calls |
| `shrink_guard_blocked` | 31 to 39 | 18 of 31 forced the replace within 3 calls and the success carries a warning. In the 3 cases checked the re-read that the hint asks for was skipped (idea: show the lost lines in the refusal; hypothesis) |
| `il1_read_overlaps_symbol` | 354 | 55% got the content in one call. The residue is [[quality-frictions:FR-9]] |
| `il3_pipe_to_trimmer` | 719, 125 sessions | Next call was a successful `run_command` in 598 (83%); `git log --oneline | head` is the commonest false alarm |
| `read_file_overflow_threshold` | 156 | 55 narrowed the next read |
| `create_file` `target_already_exists` | 36 | 34 recovered on the next call |
| `doc(update)` `missing_required_param` (`body_edits` without heading or action) | 88 | 75 recovered on the next call |
| `write_blocked_read_only` | 4 | Each recovered in one call with `workspace=`; the agent did not carry the lesson to its next call |
| `@bg_N.err` suffix refused | 8 | The bare handle is used on the next call |
| `grep` `invalid_regex` (look-around) | 9 | The error names the cause; 8 of 9 next calls are `grep` |
| `grep` and `symbols` overflow | 467 and 836 | Agents re-run with a narrower scope more often than they query the `@tool` buffer (176 against 31 for `grep`). The narrowing hint works as designed; the buffer is a low-salience affordance |
