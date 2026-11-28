---
kind: entry
status: open
title: 'T-40: edit_file refused for a structural rewrite (IL-2): the retry passes in 91% of cases, 5% go to a shell write'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Tool:** `edit_file(path, old_string, new_string)` or an `edits[]` batch on a source file with LSP support, refused by `guard_structural_rewrite` (`src/tools/edit_file/mod.rs`): a multi-line `old_string` or `new_string` whose changed lines carry a definition keyword. No override exists; single-line edits pass.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Scripts `il2_analyze.py`, `il2_retry.py`, `il2_syntax.sql` are attached to this entry. Database: `.codescout/usage.db`, 2026-11-10 to 2026-11-26, one database.

**Verdict:** `debatable`. **Severity:** `medium`.

**Observed.** 643 refusals (432 single edits, 211 `edits[]` batches). Rust 582, Python 59. Keyword: `fn ` 504. Shape of the single edits: replace 276, pure insert 150, delete 6. The next three calls of the session: `edit_code` 46.2%, `edit_file` on the same path 46.0%, a write through the shell (`sed`, `python3`, `perl`, `cd … &&`) 5.0%, other 2.8%.
- After a single-edit refusal, the `edit_file` retry succeeded in 180 of 197 cases (91%) and was refused again in 12. 124 of the 191 single retries still have a multi-line `old_string`, so the agent reshapes the edit (smaller, other anchor, another split) and `edit_file` applies it. After a refused batch the retry succeeded in 154 of 159.
- The `edit_code` route worked in 309 of 341 cases after a single edit (9% refused by its own rules) and in 161 of 177 after a batch.
- A refused batch loses every edit of the batch (the batch is atomic): 33% of the refusals.
- Protection that remains if the gate goes: `edit_file` WRITES the file when the edit introduces a parse error and answers `warning: syntax error detected after edit` (`src/tools/edit_file/mod.rs:769`); `edit_code` refuses and restores (12 refusals for 5,532 successful calls). Overall, 115 of 13,422 successful `edit_file` calls carried the warning (0.86%); among the `edit_file` calls in the six calls after an IL-2 refusal, 7 carried it (about 2% of the 334 successful retries; small numbers).
- Not measured: an edit that parses and lands in the wrong place (the [[todo-tool-misbehaviors:BUG-050]] class named in the gate's doc comment). `usage.db` cannot show it.

**Change merged 2026-11-27** into `experiments` as `8cd438132` (patch-id `c6805cf1c7160df2db2928881099d910e7ab4bf9`) with the fix `88a57baac` (patch-id `cbe507c574305f982df8d1c01ea41e54bf9f8e00`; `git show <sha> | git patch-id --stable`): variant 2 below. The evaluation is scheduled as [[2026-11-26-evaluate-il-2-applying-structural-edits-14-days-of-edit-file]] in `runtime/runtime` (`blocked`, `revisit_by` 2026-12-12); it checks first which binaries include the change.

**Ideal.** Candidates, least to most lenient: (1) keep the gate; (2) let a structural edit through `edit_file` and, for exactly the edits the gate refuses today, reject the write when it introduces a parse error, as `edit_code` does (`finalize_edit_content` already returns `Introduced`, and its caller chooses warn-and-write or reject-without-writing); (3) remove the gate and keep warn-and-write. (2) removes the retry turn in about 640 cases and the 5% shell routes, and writes no broken file; (3) saves the same turns and accepts the 2% broken writes with a warning. The wrong-place risk is the same in (2) and (3) and is not measured.

**Prompt gap.** The refusal text teaches `edit_code` and a single-line token edit, and 46% of the agents take neither first.
