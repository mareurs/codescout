# E8-8: the last leftovers of the old catalog Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the follow-ups that E8-7 left in memory `artifact-identity-state` (`NEXT`, items 1 to 5): one dead module, one function with roots it never reaches, two test names and a panic text, and the comments of `tests/cli_doc.rs` that still tell the old catalog's story.

**Architecture:** No new surface and no agent-visible change. T1 and T2 change code (T2 changes one signature). T3 and T4 change names and comments only. T5 records the result. Each task was checked against the code on `experiments` at `cdf83466f`; the checks are written into the task.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/memory/intent/`, `tests/`), `cargo nextest` through `scripts/with-slot.sh`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md`, section "The E8 tail", and the `NEXT` list of the `STATE 2026-12-06 (E8-7)` paragraph in `.codescout/memories/artifact-identity-state.md`.

## Global Constraints

- Work in the worktree `codescout-wt/e8-8` on branch `e8-8`, forked from `experiments` at `cdf83466f`. Run cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`.
- Run the full gate once, at integration: `TMPDIR=/dev/shm ./scripts/gate.sh`, in the background. Merge `experiments` into the branch first, and gate that tree.
- After any task that adds or removes lines in a `src` file, run `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features --test result_caps`. The test `truncation_sites_reach_the_real_corpus` pins line numbers of `src` files, and only a run shows that a pin moved (it happened in E8-7).
- Write every repository text in English. Agent-facing text states the current situation only (`src/prompts/README.md`): no "was removed", no "formerly".
- Commit by exact paths: `git add -- <path>`, then `git diff --cached --name-only` in a separate call, then `git commit -m ... -- <paths>`. Never bypass a hook. End each message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Merge, push and release only on the operator's word.
- A test that pins a removed behavior is deleted. A test that pins a kept behavior is not weakened.
- A comment-only task (T3 for the panic text, T4) must pass this check, which must print nothing: `git diff -U0 <base>..HEAD -- <files> | grep '^[+-]' | grep -vE '^(\+\+\+|---)' | grep -vE '^[+-]\s*//'`.

## Review Focus

- A `get` on a collection readme in a linked-worktree session must still build the table from the session's own checkout (T2: `the_table_is_built_from_the_sessions_checkout`).
- A `get` on a readme that is tracked below a nested checkout (a `.git` in `.worktrees/x`) must still read the table from that checkout, and without the `.git` it must give no table (T2: `a_readme_below_a_nested_checkout_is_read_from_that_checkout`).
- A `get` on a plain document must still give no `table` key and no refusal (T2).
- Removing `pub mod diff` must leave every target of both feature sets compiling (T1: `cargo check --all-targets`, with and without `--no-default-features`).
- A rename or a comment edit must not change the bytes of a string that a test asserts on, and a renamed test must still run (T3, T4).

---

### Task 1: Delete the dead module `link_scan::diff`

**Files:**
- Delete: `src/librarian/tools/link_scan/diff.rs`
- Modify: `src/librarian/tools/link_scan/mod.rs` (remove `pub mod diff;`, and reword the module doc, lines 1 to 8)

**Interfaces:**
- Consumes: nothing.
- Produces: nothing later tasks use.

Verified on `cdf83466f`: `diff.rs` holds only `pub const CITES_REL: &str = "cites";`. `git grep -n -E 'CITES_REL|link_scan::diff|link_scan/diff|mod diff' -- src tests bundled scripts docs/manual docs/architecture docs/conventions .codescout/memories` finds the definition, the `pub mod diff;` line, the doc line `mod.rs:8` and the memory paragraph, and no user. The hits under `.codescout/measurements/` are dated measurements; leave them.

- [ ] **Step 1: Re-run the check**

Run the `git grep` above. Expected: only the four hits named. A fifth hit is a user: stop and report it.

- [ ] **Step 2: Delete `diff.rs` and its `pub mod diff;` line**

`git rm -- src/librarian/tools/link_scan/diff.rs`. Remove `pub mod diff;` from `link_scan/mod.rs`.

- [ ] **Step 3: Reword the module doc of `link_scan/mod.rs`**

Delete the sentence "`diff` holds `CITES_REL`, the `rel` of a citation edge row." The remaining doc must still read as one paragraph: `extract` is the citation grammar, `derived_report` reads it for the legacy forms and the index build reads it for entry sections.

- [ ] **Step 4: Prove nothing broke**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo check --all-targets` and the same with `--no-default-features`. Expected: no error, no new warning.
Run the `result_caps` test (Global Constraints). Expected: pass.

- [ ] **Step 5: Commit**

`refactor(librarian): delete link_scan::diff, its only item had no user`

---

### Task 2: Narrow `readme_table` to the session's root

**Files:**
- Modify: `src/librarian/tools/get_table.rs` (`readme_table`, `load_root_and_rel_path`)
- Modify: `src/librarian/tools/get.rs` (the one caller, near line 393)
- Modify: `src/librarian/tools/get_table_tests.rs` (the doc comment of `a_readme_below_a_nested_checkout_is_read_from_that_checkout`)

**Interfaces:**
- Consumes: `root_and_rel_path(roots: &[PathBuf], full: &Path) -> Result<Option<(PathBuf, String)>>` in `src/librarian/tools/mod.rs`, unchanged. `derived_checkout_for_read(ctx) -> Result<&CurrentProject>` in the same file.
- Produces: `pub(super) fn readme_table(git_root: &Path, full: &Path) -> Result<Option<ReadmeTable>>`. `load_root_and_rel_path` becomes `fn load_root_and_rel_path(git_root: &Path, full: &Path)`.

Verified on `cdf83466f`:
- `readme_table` has one caller, `get.rs:393`, which passes `row.abs_path`. The derived `subject` (`get_derived.rs`) builds that path as `project.git_root.join(&target.rel_path)` after `derived_checkout_for_read(ctx)`, so a project exists, and `git_root` is the first root.
- Today `load_root_and_rel_path` builds `[git_root, main_root, managed_roots...]`. `containing_root` takes the first root that holds `full`, so the later roots and the `main_root` arm at the end (`if &root == main` gives `git_root`) are not reached from `get`.
- The nested-checkout narrowing is inside `root_and_rel_path` and stays. With the one root `git_root`, the result is the same.
- The refusal of `root_and_rel_path` for a lifecycle file no root holds can still occur with one root, when `full` or the root is not UTF-8 (`below` returns `None`). Keep the `Err` arm of `load_root_and_rel_path` (readme refused, any other file `Ok(None)`) and reword its doc: it must not say a "readme no root holds" is refused in general.

- [ ] **Step 1: Write the mutation check first**

In `get_table.rs`, make `load_root_and_rel_path` return `Some((git_root, rel))` from a plain prefix strip, with no `root_and_rel_path`. Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_readme_below_a_nested_checkout_is_read_from_that_checkout)'`. Expected: FAIL. Restore. This proves the existing test guards the narrowing.

- [ ] **Step 2: Change the signatures**

`readme_table(git_root: &Path, full: &Path)` and `load_root_and_rel_path(git_root: &Path, full: &Path)`: the roots are `[git_root.to_path_buf()]`. Delete the `main_root` and `managed_roots` roots and the final `match (cp, main_root)`. In `get.rs`, pass the project's `git_root` from `derived_checkout_for_read(ctx)?` (the `get` already holds it for the derived subject; reuse it if a binding exists, else call it once).

- [ ] **Step 3: Rewrite the docs**

The doc of `load_root_and_rel_path` states: the root is the session's `git_root` or a nested checkout below it, found by `root_and_rel_path`; why `get` does not hold the root and path itself (keep the nested-checkout paragraph, it is true and pinned); the `Err` arm. Remove the sentences about `main_root`, `managed_roots`, P-R7 and "a readme no root holds". The doc of `readme_table` loses "the session's git root joined with the document's index path" only if it is no longer exact. In `get_table_tests.rs` change the last sentence of the doc of the nested test ("This is why `readme_table` takes a path and finds its root, instead of being handed the session's root.") to say that `readme_table` takes the session's root and narrows it to the nested checkout.

- [ ] **Step 4: Run the covering tests**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features get_table` and `... -E 'test(a_readme_below_a_nested_checkout_is_read_from_that_checkout) | test(the_table_is_built_from_the_sessions_checkout)'`. Expected: all pass, and `get_table_tests.rs` has no new or removed test.
Run `cargo nextest run --no-default-features get` (the `get` verb tests). Expected: pass.
Run the `result_caps` test. Expected: pass.

- [ ] **Step 5: Commit**

`refactor(librarian): readme_table reads from the session's root, the roots get never reached are gone`

---

### Task 3: Rename the two tests whose names tell the old story

**Files:**
- Modify: `src/librarian/tools/read_gate_tests.rs` (line 282)
- Modify: `src/memory/intent/boxes.rs` (lines 5565 to 5573)

**Interfaces:**
- Consumes/Produces: nothing. Test names are cited only in code: `git grep -n -E 'resolves_it|with_no_old_catalog_row'` finds the two definitions, a memory paragraph and files under `docs/issues/archive/`, `docs/trackers/ecc-integration/evidence/` and an old plan, which are history and stay.

Verified on `cdf83466f`: `a_key_in_the_id_of_a_read_is_refused_before_the_old_catalog_resolves_it` asserts that `get`, `graph`, `state_at` and `event_list` on a key in a not-opted-in checkout refuse with the text "reads come from its derived index". The "Mutation:" line of its doc says what it guards: the `derived_checkout_for_read` call of `refuse_read_with_no_index`. `a_write_on_an_entry_file_with_no_old_catalog_row_writes_it` writes a hand-made entry file through `box_now`; the panic text says "with no row".

- [ ] **Step 1: Rename**

- `a_key_in_the_id_of_a_read_is_refused_before_the_old_catalog_resolves_it` becomes `a_key_in_the_id_of_a_read_is_refused_in_a_checkout_that_has_not_opted_in`.
- `a_write_on_an_entry_file_with_no_old_catalog_row_writes_it` becomes `a_write_on_an_entry_file_written_by_hand_writes_it`.
- The panic text `a write on an entry file with no row: {e:#}` becomes `a write on an entry file written by hand: {e:#}`.
- If a doc line above either test names the old catalog, make it say what the test pins now. Change no assertion and no asserted string.

- [ ] **Step 2: Run the renamed tests by their new names**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_key_in_the_id_of_a_read_is_refused_in_a_checkout_that_has_not_opted_in) | test(a_write_on_an_entry_file_written_by_hand_writes_it)'`. Expected: 2 passed (a rename that does not run shows 0 tests).
Run the `result_caps` test. Expected: pass.

- [ ] **Step 3: Commit**

`test(librarian): name the two tests for what they pin, not for the old catalog`

---

### Task 4: Sweep the comments of `tests/cli_doc.rs`

**Files:**
- Modify: `tests/cli_doc.rs` (comments only)

**Interfaces:** none.

Verified on `cdf83466f`: `git grep -n -iE 'old catalog|old-catalog|old_catalog' -- tests/cli_doc.rs` gives lines 156, 1177, 1181, 1297, 1640, 1696 and 1697; the doc of `extract_created_id` (about lines 303 to 304) says "the old catalog's create result carries one". Today a checkout that has not opted in is refused on a read (`derived_checkout_for_read`, pinned by `read_gate_tests.rs`), and no test of this file reads an old catalog.

- [ ] **Step 1: Find every line and read what the code does**

Run the `git grep` above and add the doc of `extract_created_id`. For each comment, read the test or helper it sits on, and state in the commit body what the code does now. Do not guess: for the comment at line 156, read `run_cmd` and the tests that call `opt_in`; for 1696 to 1697, read `create_note` and `opted_in_repo`.

- [ ] **Step 2: Rewrite each comment to the present**

State what the code does and why, with no history. A comment that is only history is deleted. Keep line counts the same or smaller where you can; do not touch any code line, string, or identifier (the helper named `id_at` and the test names stay).

- [ ] **Step 3: Prove it is comment-only and the file still passes**

Run the comment-only check (Global Constraints) with `-- tests/cli_doc.rs`. Expected: no output.
Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features --test cli_doc`. Expected: all pass.
Run `git grep -n -iE 'old catalog|old-catalog|old_catalog' -- tests/cli_doc.rs`. Expected: no output, or only a line that is true today (name it in the report).

- [ ] **Step 4: Commit**

`docs(tests): cli_doc comments say what the CLI reads now`

---

### Task 5: Record the result

**Files:**
- Modify: `.codescout/memories/artifact-identity-state.md` (a `STATE 2026-12-07 (E8-8)` paragraph above the E8-7 paragraph; mark items 1 to 5 of `NEXT` done there)
- Modify: `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (one line in the tail section: the five follow-ups are done in E8-8, with the commit hashes)

**Interfaces:** none.

- [ ] **Step 1: Write the memory paragraph**

Name each commit of T1 to T4, what each verified, and the deferred minors of the E8-7 final review that stay (`state_at.rs:332` and `:347`, `timemachine_smoke.rs:36`, `delete_derived_tests.rs:63` and `:116`, `boxes.rs:1141-1142`, `docs/trackers/legibility-backlog.md:20`). Say what is still with the operator: the gate and merge of `e8-8`, the push of `experiments`, the removal of the worktrees `e8-2` to `e8-8`, the old machine files, the `buddy` release.

- [ ] **Step 2: Edit the roadmap line**

One sentence, with the hashes. The commit hashes come from `git log --oneline` of the branch.

- [ ] **Step 3: Commit**

`docs(memory): record E8-8`
