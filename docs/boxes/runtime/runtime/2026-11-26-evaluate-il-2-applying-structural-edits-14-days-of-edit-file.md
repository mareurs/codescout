---
kind: entry
status: done
title: 'Evaluate IL-2 applying structural edits: 14 days of edit_file after 8cd438132'
closed: 2026-12-12
created: 2026-11-26
entry_kind: measurement
log:
- '2026-11-26 blocked created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-12 blocked -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-12
topics:
- tool-usage
- edit_file
---

**Waits on:** 14 full days of `usage.db` rows from binaries that include the change, merged into `experiments` on 2026-11-27 as `8cd438132` (patch-id `c6805cf1c7160df2db2928881099d910e7ab4bf9`) with the fix `88a57baac` (patch-id `cbe507c574305f982df8d1c01ea41e54bf9f8e00`). Evaluate on 2026-12-12 (`revisit_by`). Spec: `docs/superpowers/specs/2026-11-26-il2-apply-structural-edits-design.md`. Baseline, scripts and numbers: entry `codescout/tool-usage-patterns` T-40 (`2026-11-26-t-40-edit-file-refused-for-a-structural-rewrite-il-2-the`), folder `files/2026-11-26-t-40-edit-file-refused-for-a-structural-rewrite-il-2-the/`.

**Step 1, adoption, before any comparison.** Sessions run different binaries. Count calls per `codescout_sha` since 2026-11-28 and test each with `git merge-base --is-ancestor 8cd438132 <sha>`. A refusal of family `il2_structural_edit` after the merge can only come from a binary that lacks the change: its count against the multi-line `edit_file` edits is a second reading of adoption. If fewer than 80% of the `edit_file` calls come from binaries that include the change, move `revisit_by` out one week (`codescout box runtime/runtime edit <entry> '{"fields":{"revisit_by":"<date>"}}'`) and stop. The window starts on the first full day after most sessions run the new binary, not on the merge day.

**Step 2, read** (one database, `sqlite3 .codescout/usage.db`; baselines are 2026-11-10 to 2026-11-26, 16 days):
- `il2_structural_edit` refusals: baseline 643; expected near zero, from old binaries only.
- `edit_would_break_syntax` on `edit_file` rows (`err_family='edit_would_break_syntax' AND tool_name='edit_file'`): the new rejection. Expected about 2% of the edits the gate used to refuse, so about one a day. Review if it exceeds 5% of the formerly refused edits.
- `edit_file` successes whose answer carries `syntax error detected after edit`: baseline 115 of 13,422 (0.86%). Review if the rate doubles (above 1.7%).
- `run_command` calls that write a source file (`sed`, `python3`, `perl`, `cd … &&`) within 3 calls after an `edit_file` call: baseline 32 of 643 refusals (5%). Expected to fall. `il2_analyze.py` in the T-40 folder prints it.
- `edit_code` calls per day: baseline 297 in 16 days right after a refusal. A fall is expected and is not a defect: the retry turn is gone.
- Blind spots: `usage.db` cannot show an edit that parses and lands in the wrong place ([[todo-tool-misbehaviors:BUG-050]]); `input_json` is empty for rows of a server without `--debug`; the scripts group by day, not by binary, so they mix regimes until adoption is near complete.

**Done when:** the figures are written in T-40 (`codescout box codescout/tool-usage-patterns edit <T-40> ...`), T-40 is closed `recorded` with the verdict, and this entry is closed `done` with the figures. If a threshold is crossed, file a decision here that names the review.

## Closed

Evaluated 2026-12-12. Figures and verdict are in codescout/tool-usage-patterns T-40: il2 refusals 581 to 0, adoption 100% (76 shas), would-break-syntax about 0.4% of formerly refused edits (bar 5%), syntax-warning rate 0.52% (bar 1.7%). No threshold crossed. The first reading of a rise in shell write routes was a rate artefact (absolute count steady, edit_file volume fell); see T-40.
