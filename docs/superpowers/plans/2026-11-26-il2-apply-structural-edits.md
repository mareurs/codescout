# IL-2 Applies Structural Edits Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A multi-line `edit_file` edit of source that the IL-2 gate refuses today is applied, and the write is rejected only when the edit introduces a tree-sitter parse error.

**Architecture:** `guard_structural_rewrite` stops returning an error and becomes a classifier (`structural_keyword`). The single-edit path checks the introduced parse error before `commit_edit` for structural edits. The batch pre-pass records structural indices instead of refusing, and a batch whose final content introduced a parse error is rejected before the atomic write. Task 1 is one commit; Task 2 schedules the evaluation after the merge.

**Tech Stack:** Rust (codescout), prompt and manual markdown.

**Spec:** `docs/superpowers/specs/2026-11-26-il2-apply-structural-edits-design.md`

## Global Constraints

- The new rejection message contains `left the file syntactically invalid` and does NOT contain `contains a symbol definition` or `is blocked for structural edits` (`src/usage/db.rs` line 1104 tests those first and would count it as `il2_structural_edit`).
- Only a tree-sitter parse error introduced by the edit rejects the write (`introduced` from `finalize_edit_content`; `has_syntax_errors(after) && !has_syntax_errors(before)` for a batch). The Python indentation scanner stays write-then-warn.
- Edits the gate never refused keep write-then-warn, in the same order as today.
- No new parameter, mode or marker. Keep the classifier arm for `il2_structural_edit` in `src/usage/db.rs` (history).
- Keep `src/prompts/source.md` line 9 unchanged (advice; the IL-1 test splits the text on `2. NEVER`).
- Agent-facing text states the current behavior only, with no history.
- Gate: `./scripts/gate.sh`. In a linked worktree: targeted tests per commit (`scripts/with-slot.sh cargo test --lib -- <filters>`; cargo takes one filter before `--`, more after it), the gate once at integration (`docs/RELEASE.md`). Commit by pathspec; leave `Cargo.lock` out.

## Review Focus

- A Rust structural single edit that parses is applied, and the file holds exactly the expected bytes.
- A structural edit that introduces a parse error leaves the file byte-identical, and its error text classifies as `edit_would_break_syntax`.
- A batch with one structural edit and one safe edit: applied together when the result parses, and neither applied when it does not.
- A Python structural edit whose only problem is indentation is written with the warning, not rejected.
- A structural edit on a file that already had a parse error before the edit is applied (`finalize_edit_content` answers `Clean` for it).
- A non-structural edit that breaks syntax (a single-line edit, a TOML file) is still written with the warning.

---

### Task 1: Apply the edit; reject only an introduced parse error; rewrite the texts

**Files:**
- Modify: `src/tools/edit_file/mod.rs` (`guard_structural_rewrite` L388-433, `infer_edit_hint` L360, the call at L829, the batch pre-pass L640-690 and the write at L745-770, `perform_edit` L950-1239 near `commit_edit`, the tool description L453)
- Modify: `src/tools/edit_file/tests.rs` (the unit tests of the guard near L4636-4920, the integration tests near L4971-5010)
- Modify: `src/usage/db.rs` (tests only: one table row near L4658)
- Modify: `src/prompts/mod.rs` (arm `il2_structural_edit` near L744; the test that requires it near L1075)
- Modify: `src/prompts/guides/iron-laws-detail.md` (Iron Law 2 section from L33)
- Modify: `docs/manual/src/tools/edit-file-structural-gate.md` (retitle, describe the new rule; keep the path) and the link text in `docs/manual/src/tools/editing.md` L149

**Interfaces:**
- Consumes: `find_def_keyword(s: &str, lang: &str) -> Option<&'static str>`, `lines_only_in`, `detect_lsp_language`, `finalize_edit_content` (returns `RepairResult::{Clean, Repaired, Introduced}`), `crate::ast::{detect_language, has_syntax_errors}`.
- Produces: `fn structural_keyword(path: &str, old_string: &str, new_string: &str) -> Option<&'static str>` (same scope and diff-aware rule as the old guard: `is_source_path`, an LSP language, multi-line old or new, definition keyword on a changed line); `fn structural_syntax_refusal(keyword: &str, hint: &str) -> super::RecoverableError`.

- [ ] **Step 1: Write the failing tests** in `src/tools/edit_file/tests.rs`, using the helpers the neighbouring `edit_file` tests use (`test_ctx`, `tempdir`, a file under the project root). Names and assertions:
  - `a_structural_single_edit_that_parses_is_applied`: on a `.rs` file, replace `fn old() {\n    1\n}` with `fn renamed() {\n    2\n}`; `Ok`, and the file holds exactly the new text.
  - `a_structural_single_edit_that_breaks_the_parse_writes_nothing`: new text `fn broken( {\n    1\n}`; `Err`; the file is byte-identical to before; the message contains `left the file syntactically invalid` and does not contain `contains a symbol definition`.
  - `a_structural_edit_on_a_file_that_already_failed_to_parse_is_applied`: the file already has an unclosed brace elsewhere; the structural edit returns `Ok` and is written.
  - `a_structural_batch_that_parses_is_applied`: `edits[]` of one structural and one single-line edit; `Ok`; both applied.
  - `a_structural_batch_that_breaks_the_parse_writes_nothing`: the same batch with a broken structural edit; `Err`; the file is byte-identical, so the safe edit is not applied either; the message names the structural index.
  - `a_python_structural_edit_with_only_an_indentation_error_is_written_with_the_warning`: a `def` replacement that dedents to a column no block has; `Ok` with `warning` present, file written.
  - `a_non_structural_edit_that_breaks_syntax_still_writes_and_warns`: a single-line edit on a `.rs` file that unbalances a brace; `Ok` with `warning`, file written.
  - In `src/usage/db.rs`, add a row to the table-driven classifier test near L4658: tool `edit_file`, the new message text, expected `Some("edit_would_break_syntax")`.

- [ ] **Step 2: Run them and watch them fail.**
  Run: `scripts/with-slot.sh cargo test --lib -- a_structural a_python_structural a_non_structural usage::db`
  Expected: the structural-edit tests FAIL with `edit contains a symbol definition` or a missing function; record which fail for which reason. `a_non_structural_edit_that_breaks_syntax_still_writes_and_warns` should pass already (it pins unchanged behavior).

- [ ] **Step 3: Implement.**
  - Replace `guard_structural_rewrite` with `structural_keyword` (signature above). Keep its body's scope checks and diff-aware logic; return `old_kw.or(new_kw)`. Update its doc comment: it names the edits that get the stricter write policy, not a refusal.
  - Add `structural_syntax_refusal`: message `edit_file left the file syntactically invalid after a structural edit ({keyword:?}) — nothing was written`, hint from `infer_edit_hint` plus one clause saying to check brackets, quotes and indentation.
  - Single edit: delete the `guard_structural_rewrite(...)?` call at L829. In `perform_edit`, after `finalize_edit_content` and before `commit_edit`, return `structural_syntax_refusal` when `introduced` is true and `structural_keyword(path, old_string, new_string)` is `Some`. Leave the order write-then-warn for every other case.
  - Batch: in the pre-pass collect `Vec<(usize, &'static str)>` of structural edits and refuse nothing; delete the abort block. After the edits are applied in memory and before the atomic write, if that list is not empty and the final content has a tree-sitter parse error that `original` did not, return one `RecoverableError` that names the first structural index and says nothing was written. Keep `broke_syntax` and the warning for the other batches.
  - Do not touch `perform_edit`'s insert/prepend/append paths.

- [ ] **Step 4: Update the existing tests.** Rename `guard_structural_rewrite` to `structural_keyword` in the unit tests near L4636-4920 and turn `.is_ok()` into `.is_none()` and `.is_err()` into `.is_some()`. The tests that read `unwrap_err()` messages (near L4883 and L4901) check the hint text: move those assertions to `infer_edit_hint` or to the new `structural_syntax_refusal`. The integration tests near L4971-5010 that expect a refusal for a structural rename on Python now expect the edit to be applied when it parses; keep each test's intent in its name.

- [ ] **Step 5: Rewrite the texts.**
  - Tool description (L453) and any `long_docs` text: remove any claim that structural edits are refused.
  - `src/prompts/guides/iron-laws-detail.md` Iron Law 2: `edit_code` places and replaces a symbol by name, through the language server; `edit_file` applies a text edit of any shape, and a structural edit that would leave a parse error is not written.
  - `src/prompts/mod.rs`: delete the `il2_structural_edit` arm of `refusal_predicate` and the test that requires it; keep the other arms.
  - `docs/manual/src/tools/edit-file-structural-gate.md`: retitle, describe the rule in current terms; update the link text in `editing.md`.
  - Search the whole repository for leftovers before the commit: `grep -rn "symbol definition\|use symbol tools\|structural edit\|Hard Gate" src docs/manual .codescout/system-prompt.md tests` and fix what states the old behavior (history archives and boxes stay).

- [ ] **Step 6: Run the targeted tests.**
  Run: `scripts/with-slot.sh cargo test --lib -- edit_file usage::db prompts server::`
  Expected: all PASS, including the seven new tests.

- [ ] **Step 7: Format and lint.**
  Run: `rustfmt --edition 2021 --check src/tools/edit_file/mod.rs src/tools/edit_file/tests.rs src/prompts/mod.rs src/usage/db.rs` and `scripts/with-slot.sh cargo clippy --workspace --all-targets --features local-embed -- -D warnings`
  Expected: clean. Clippy finds a dead helper if `guard_structural_rewrite` left one.

- [ ] **Step 8: Commit** the files by pathspec, message `feat(edit_file): a structural edit is applied unless it introduces a parse error; IL-2 no longer refuses`, citing the spec path.

### Task 2: Schedule the evaluation

**Files:**
- Create: an entry in `runtime/runtime` (box call, no file path to edit by hand)

**Interfaces:**
- Consumes: the merge SHA and patch-id of Task 1 (`git show <sha> | git patch-id --stable`).
- Produces: a `blocked` entry with a `revisit_by` date.

- [ ] **Step 1 (after the merge): File the entry.** `codescout box runtime/runtime add --title "Evaluate IL-2 applying structural edits: ..." --kind measurement --status blocked --text body - '{"fields":{"topics":["tool-usage","edit_file"],"revisit_by":"<date>"}}'`, with `<date>` 14 days after the first full day on which most sessions run a binary that includes the change. The body copies the evaluation section of the spec: adoption check with `git merge-base --is-ancestor <sha> <codescout_sha>`, the figures to read, the baselines (`il2` refusals 643, `edit_file` warning rate 0.86%, shell routes 5% of 643, `edit_code` 297 after a refusal) and the review thresholds. Point at the scripts attached to T-40.
- [ ] **Step 2: Add one line to T-40** with the merge SHA, the patch-id and the entry key; commit by pathspec.

## Self-Review

- Spec coverage: apply the edit (Task 1 step 3), reject only an introduced parse error for formerly refused edits (step 3), batch (steps 1, 3), classifier message (Global Constraints, step 1 db row), texts (step 5), evaluation (Task 2).
- Types: `structural_keyword` and `structural_syntax_refusal` are defined once in Task 1 and used only there.
- Proportion: one code task, because the code, the tests and the texts must change together.
