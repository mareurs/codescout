---
status: done
---

# IL-2 stops refusing: a structural edit_file edit is applied unless it leaves a parse error

Date: 2026-11-26. Size: a small change. Status: approach chosen by the user in conversation (variant 2 of three); this short design awaits approval.

## Intent

`edit_file` refuses a multi-line edit of a source file that changes a line with a definition keyword (`fn `, `def `, `struct `, …) and sends the agent to `edit_code`. The refusal has no override. The user's priority is the least friction (see the IL-1 design, `2026-11-26-il1-serve-the-range-design.md`), and the IRON LAW in `CLAUDE.md` says: do what the agent meant, refuse only what you cannot read or undo.

## Measured basis (T-40, `codescout/tool-usage-patterns`; scripts attached to it; `.codescout/usage.db`, 2026-11-10 to 2026-11-26, one database)

- 643 refusals: 432 single edits, 211 `edits[]` batches (a refused batch loses every edit of the batch). Rust 582, Python 59.
- Next three calls: `edit_code` 46.2%, `edit_file` on the same path 46.0%, a write through the shell 5.0%, other 2.8%.
- After a refused single edit the `edit_file` retry succeeded in 180 of 197 cases (91%); 124 of the 191 single retries still have a multi-line `old_string`. The agent reshapes the edit and `edit_file` applies it: the gate costs a turn and does not change the tool. After a refused batch the retry succeeded in 154 of 159.
- Without the gate the only protection is the syntax check, and today it warns after writing: 115 of 13,422 successful `edit_file` calls carried the warning (0.86%); among the retries after an IL-2 refusal, 7 of 334 (about 2%, small numbers). `edit_code` refuses and restores instead (12 refusals for 5,532 successful calls).
- Not measured: an edit that parses and lands in the wrong place ([[todo-tool-misbehaviors:BUG-050]], named in the gate's doc comment). `usage.db` cannot show it, and it is the same risk in every variant that drops the gate.

## Goals

- A multi-line `edit_file` edit that the gate refuses today is applied.
- If such an edit leaves a parse error that the file did not have, nothing is written, and the answer says so in one line. This is the policy `edit_code` already has.
- The 5% shell routes and the retry turns go away.

## Non-goals and anti-goals

- No change to edits the gate never refused (single-line edits, non-source files, languages without LSP support, `replace_all`): they keep warn-and-write.
- No new parameter, no mode, no second tool for this. One method per job.
- No marker or note on a successful structural edit.
- The Python indentation scanner stays a warning (write, then warn). Its comment says a false positive must cost a note, not a rewrite. Only a tree-sitter parse error introduced by the edit rejects the write. (My call, see Left to the builder.)
- Not a claim that `edit_file` is as good as `edit_code` for placing a symbol. Iron Law 2 stays in the prompt as advice.

## Approaches

1. **Keep the gate.** About 640 wasted turns in 16 days, and 5% shell routes with no syntax check. Rejected.
2. **Apply the edit and reject the write when it introduces a parse error (chosen).** Removes the refusal in about 98% of cases and writes no broken file. `finalize_edit_content` already returns `Introduced`, and its caller chooses the policy.
3. **Remove the gate and keep warn-and-write.** Same turns saved, and about 2% of the edits write a broken file with a warning. In the measured data it adds nothing over 2 except that risk. Rejected, unless the user wants the strict minimum of friction.

## Design

In `src/tools/edit_file/mod.rs`:

- `guard_structural_rewrite` no longer returns an error. It becomes a classifier that answers the definition keyword the gate would have refused on, or nothing. The scope is the same: `is_source_path`, an LSP language, a multi-line `old_string` or `new_string`, diff-aware lines (`lines_only_in`).
- Single edit: the call at line 829 becomes `let structural = …`. The check for a parse error introduced by the edit (`introduced` from `finalize_edit_content`) moves BEFORE `commit_edit`. For a structural edit with `introduced` set, return a `RecoverableError` and write nothing. For every other edit the order stays: write, then warn.
- Batch: the pre-pass (lines 640-690) records the indices of the structural edits and refuses nothing. After the edits are applied in memory, if any edit was structural and the final content has a tree-sitter parse error that the original did not have, return one error that names the structural indices, and write nothing.
- The new message must contain `left the file syntactically invalid` and must NOT contain `contains a symbol definition` or `is blocked for structural edits`: the classifier in `src/usage/db.rs` (line 1104) tests those two phrases first and would count the new refusal as `il2_structural_edit`, which would corrupt the evaluation. Suggested text: `edit_file left the file syntactically invalid after a structural edit ({keyword:?}) — nothing was written`, with the hint from `infer_edit_hint`. The classifier arm for the old family stays, so history keeps its family.

## Surfaces that name the old behavior (change in one commit)

- `src/tools/edit_file/mod.rs`: the doc comments of the guard and `infer_edit_hint`, the batch pre-pass comment, the tool description if it names the gate (builder greps), and the tests that expect the refusal (search `symbol definition`, `structural`, `blocked` in `src/tools/edit_file/tests.rs`).
- `src/prompts/guides/iron-laws-detail.md` (Iron Law 2 section, lines 33 and after, with the quoted error).
- `src/prompts/mod.rs`: the `il2_structural_edit` arm of `refusal_predicate` (line 744) and the test that requires it (line 1075).
- `docs/manual/src/tools/edit-file-structural-gate.md` and its link in `editing.md:149`: describe the new rule. Keep the file path so links hold; retitle.
- `src/prompts/source.md` line 9 (`NEVER edit_file structural code → edit_code`) stays: it is advice, and the IL-1 test splits the text on `2. NEVER`. No `ONBOARDING_VERSION` bump unless the builder finds the line in the `onboarding_prompt` slice or `builders.rs` (README § Versioning).
- Agent-facing text states the current behavior only.

## Constraints

- Gate: `./scripts/gate.sh`; a linked worktree runs targeted tests, and the gate once at integration (`docs/RELEASE.md`). The shared checkout has peers: commit by pathspec.
- The IL-1 lesson: a doc under `docs/manual/` described the old refusal and no test pinned it. The builder searches the whole repository for the old wording before the commit.

## Left to the builder

- The exact wording of the new message and the classifier name for the keyword, within the constraints above.
- Whether the `edits[]` batch message names the first structural index only or all of them (the old one named all).
- Tests, each with a case: a structural single edit that parses is applied; one that introduces a parse error writes nothing and the file is byte-identical; a structural batch with a parse error writes nothing; a Python structural edit with an indentation error only is written with the warning; a non-structural edit that breaks syntax still writes and warns; the new refusal classifies as `edit_would_break_syntax`, not `il2_structural_edit`.

## Evaluation after the change

A box entry in `runtime/runtime`, `blocked`, with a `revisit_by` 14 days after the first full day on which most sessions run a binary that includes the change (the IL-1 evaluation found that sessions run different binaries; check `codescout_sha` with `git merge-base --is-ancestor`). Read from `usage.db`, with the scripts attached to T-40: `il2_structural_edit` refusals (expected: only from old binaries), `edit_would_break_syntax` on `edit_file` rows (expected: about 2% of the edits the gate refused), `edit_file` calls with the syntax warning (baseline 0.86%), the share of `run_command` write routes after an `edit_file` call (baseline 5% of 643), and `edit_code` calls per day (baseline: 297 in 16 days after a refusal). Review the change if the warning rate of `edit_file` doubles or the new refusal exceeds 5% of the formerly refused edits.
