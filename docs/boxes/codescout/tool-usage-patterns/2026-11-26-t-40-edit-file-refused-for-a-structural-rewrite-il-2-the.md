---
kind: entry
status: recorded
title: 'T-40: edit_file refused for a structural rewrite (IL-2): the retry passes in 91% of cases, 5% go to a shell write'
closed: 2026-12-12
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-12 open -> recorded codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-12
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

**Evaluation 2026-12-12 (IL-2 after `8cd438132`).** One database (`.codescout/usage.db`), window 2026-11-28 to 2026-12-11 (14 full days), read on 2026-12-12. The baseline was recounted from the same database today for the same dates (2026-11-10 to 2026-11-26) and is lower than the figures above: 581 refusals (not 643), 11,839 successful `edit_file` calls (not 13,422), 106 syntax warnings (not 115). The cause of the difference was not investigated. Ratios below use the recounted baseline. Overall `edit_file` volume fell, from 13,030 calls in 17 days (766 a day) to 4,401 in 14 days (314 a day), so only rates compare.
- Adoption: 76 distinct `codescout_sha` values with 4,442 `edit_file` calls since 2026-11-28; every one is a descendant of `8cd438132` (`git merge-base --is-ancestor`), none NULL or unknown. 100% against the 80% bar.
- `il2_structural_edit` refusals: 0 (baseline 581).
- `edit_would_break_syntax` on `edit_file`: 2 in 14 days. The formerly refused edits ran at about 34 a day (581 in 17 days), about 480 in the window, so about 0.4% against the 5% review bar (an estimate: the gate is gone and the old population cannot be counted directly).
- Successful `edit_file` calls with `syntax error detected after edit`: 22 of 4,237 (0.52%); recounted baseline 106 of 11,839 (0.90%); review bar 1.7%.
- Within 3 calls of the same session after any `edit_file` call: `edit_code` 14.8% to 7.0% (1,934 of 13,030 to 307 of 4,401); a retry of `edit_file` on the same path 41.1% to 27.6%. The fall of `edit_code` is expected.
- Shell write routes: a first count (any `sed`/`perl`/`tee`/redirect/Python write that names a source file, within 3 calls after an `edit_file` on a source file) gave 2.7% (283 of 10,600) to 6.3% (217 of 3,444), a rise. It was a rate artefact. A strict count (a command that rewrites a source file in place: `sed -i`, `perl -i`, `tee`, Python write, `git apply`, `patch`) gives 176 in the 17 baseline days (10.4 a day) and 171 in the 14 window days (12.2 a day): the absolute number is steady. The rate rose because the denominator fell: `edit_file` on source files from 624 to 246 calls a day, `edit_code` from 290 to 77 a day, all tool calls from 8,740 to 6,215 a day. 168 of the 171 follow a successful `edit_file` (5.1% of 3,319), none follows a refusal. In the baseline 19 of 579 refusals (3.3%) were followed by such a write; that route is gone. Why the edit tools fell more than the total (a change of the work mix, or something else) was not investigated.
- The first, loose count and the strict count are the scripts `il2_shell3.py` and `il2_cause2.py` in this entry's folder.
- Scripts: `il2_eval.py` (next-3 labels per class) and `il2_shell3.py` (shell write routes by session) in this entry's folder.

**Verdict (2026-12-12): `IL-2` did what it was meant to do.** The refusal family is gone, the new rejection is rare, and the rate of broken writes did not rise. No threshold was crossed. No open item remains for IL-2. One question outside it stays unanswered: why `edit_file` and `edit_code` calls fell by 59% and 73% a day while all tool calls fell by 29%.

**Ideal.** Candidates, least to most lenient: (1) keep the gate; (2) let a structural edit through `edit_file` and, for exactly the edits the gate refuses today, reject the write when it introduces a parse error, as `edit_code` does (`finalize_edit_content` already returns `Introduced`, and its caller chooses warn-and-write or reject-without-writing); (3) remove the gate and keep warn-and-write. (2) removes the retry turn in about 640 cases and the 5% shell routes, and writes no broken file; (3) saves the same turns and accepts the 2% broken writes with a warning. The wrong-place risk is the same in (2) and (3) and is not measured.

**Prompt gap.** The refusal text teaches `edit_code` and a single-line token edit, and 46% of the agents take neither first.

## Closed

IL-2 evaluated on 2026-12-12: refusals 581 to 0, adoption 100%, broken-write rate not up. Figures and the open item (shell write routes after edit_file rose from 2.7% to 6.3%, cause not investigated) are in this entry.
