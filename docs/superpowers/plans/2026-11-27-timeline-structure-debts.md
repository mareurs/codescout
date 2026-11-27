# Timeline Structure Debts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pay the four structure debts that the entry still lists after `d916a63bc`, with no change of behavior.

**Architecture:** Each debt is one small, independent refactor. Task 1 makes one place own the `Superseded by` label. Task 2 lists the repository once in `resolve_olds`. Task 3 moves the `judge_box_with` tests next to `judge_box_with`. Task 4 splits `anchor.rs` along the line that already exists between hashing and `prepare`.

**Tech Stack:** Rust (the `codescout` crate), `cargo nextest`, the project gate `./scripts/gate.sh`.

**Spec:** the residual `docs/boxes/runtime/residuals/2026-11-22-the-timeline-code-judges-a-box-twice-per-open-view-and.md`, section "Still open". Each debt was read at the bytes on 2026-11-27 (see the facts under each task).

## Global Constraints

- No change of behavior. Every test that passes before a task passes after it, with the same name.
- Work in a linked worktree. Run targeted tests per commit (`scripts/with-slot.sh cargo test <filter>`), the gate once at integration.
- Write all text in English. Doc comments state the current situation only.
- Do not run box write verbs and do not close the residual in a task; the integrator does that.

## Review Focus

- A successor key that holds `]`, `*` or `:` must not break the label that task 1 writes and parses. Pinned in task 1.
- A path that git lists twice (a merge conflict lists one per stage) must still appear once after task 2. Pinned in task 2.
- Every `use crate::librarian::lifecycle::anchor::...` in the tree must still compile after task 4, unchanged. Pinned in task 4.

---

### Task 1: One owner for the `Superseded by` label

Facts: `SUPERSEDED_BY` is `pub(super) const ... = "Superseded by"` at `src/librarian/lifecycle/timeline/load.rs:42` and the parser compares labels with it (`load.rs:294`). `src/memory/intent/decisions.rs:406` writes the line with the literal `format!("**Superseded by:** [[{new_key}]]")`.

**Files:**
- Modify: `src/librarian/lifecycle/timeline/load.rs`, `src/memory/intent/decisions.rs:406`

**Interfaces:**
- Produces: `pub fn superseded_by_line(new_key: &str) -> String` in `timeline::load`, returning exactly `**Superseded by:** [[<new_key>]]`.

- [ ] **Step 1: Write the failing test** in `load.rs` tests: `superseded_by_line_is_what_the_loader_reads_back`. Build a decision document whose body holds `superseded_by_line("2026-11-10-new")`, load it with the `Repo` helper the neighboring tests use, and assert the document has one relation whose label equals `SUPERSEDED_BY` and whose target key is `2026-11-10-new`. Add a second case with a key that holds `-x.y` and assert the same.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib superseded_by_line` — expected: FAIL, function not defined.
- [ ] **Step 3: Add `superseded_by_line`** next to `SUPERSEDED_BY`, built from the constant: `format!("**{SUPERSEDED_BY}:** [[{new_key}]]")`.
- [ ] **Step 4: Replace the literal** at `decisions.rs:406` with a call to `superseded_by_line`. Leave the test strings in `decisions.rs`, `timeline.rs` and `write.rs` as literals: they pin the written bytes.
- [ ] **Step 5: Run** `scripts/with-slot.sh cargo test --lib superseded` and `scripts/with-slot.sh cargo test --test cli_box supersede` — expected: PASS. Check that changing the constant to `"Replaced by"` makes the new test and the literal-pinning tests fail (a mutation check); undo it.
- [ ] **Step 6: Commit** `refactor(timeline): the Superseded by line is written by the code that parses it`.

### Task 2: List the repository once in `resolve_olds`

Facts: `resolve_olds` (`decisions.rs:115`) calls `KeyIndex::from_paths(repo_markdown(root)?)` at line 117 and later `load_for_box(root, &dirs)` at line 164, and `load_for_box` calls `repo_markdown(root)` again (`load.rs:382-383`). The private `load_with(root, listed, box_dirs)` already takes the list.

**Files:**
- Modify: `src/librarian/lifecycle/timeline/load.rs` (visibility), `src/memory/intent/decisions.rs:115-164`

**Interfaces:**
- Produces: `pub fn load_for_box_in(root: &Path, listed: Vec<String>, box_dirs: &[String]) -> anyhow::Result<DocSet>` in `timeline::load`, which is `load_with` made public under that name. `load_for_box` calls it.

- [ ] **Step 1: Write the failing test** in `load.rs` tests: `load_for_box_in_gives_the_docset_of_load_for_box`. With the `Repo` helper, track two decisions and a readme, then assert that `load_for_box_in(root, repo_markdown(root)?, dirs)` and `load_for_box(root, dirs)` have equal `paths(&set)` and equal `docs`. Add a case with an untracked but not ignored decision file, which both must list.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib load_for_box_in` — expected: FAIL, function not defined.
- [ ] **Step 3: Rename `load_with` to `load_for_box_in` and make it `pub`; keep `load_for_box` as the one-line caller.** The caller at `load.rs:455` follows the rename.
- [ ] **Step 4: In `resolve_olds`, call `repo_markdown(root)?` once**, build the index from `listed.clone()`, and pass `listed` to `load_for_box_in` at line 164. Drop the now unused `load_for_box` import there if nothing else uses it.
- [ ] **Step 5: Run** `scripts/with-slot.sh cargo test --lib decisions` and `scripts/with-slot.sh cargo test --test cli_box supersede` — expected: PASS. The count of listings is not asserted by a test (the git call is real); the review reads the diff for exactly one `repo_markdown` call in `resolve_olds`.
- [ ] **Step 6: Commit** `refactor(decisions): resolve_olds lists the repository once`.

### Task 3: Move the `judge_box_with` tests to `judge.rs`

Facts: `judge_box_with` lives in `src/cli/boxes/judge.rs:52`. Six tests call it from `src/cli/boxes/timeline.rs` (lines 968 to 1231, an import and six tests, among them `counts_of_box` and `an_event_that_names_an_ended_decision_does_not_make_a_decision_suspect`). They share helpers with other tests of `timeline.rs`.

**Files:**
- Create: `src/cli/boxes/judge_fixtures.rs` (`#[cfg(test)]`, declared in `src/cli/boxes/mod.rs`)
- Modify: `src/cli/boxes/judge.rs` (a `#[cfg(test)] mod tests`), `src/cli/boxes/timeline.rs`

- [ ] **Step 1: Record the test list before the move:** `scripts/with-slot.sh cargo test --lib -- --list 2>/dev/null | grep -c ': test'` and save the names of the six tests.
- [ ] **Step 2: Move the helpers that both files use** (for example `hash_of` and the document builders the six tests call) to `judge_fixtures.rs` as `pub(super)` items; `timeline.rs` imports them from there. No helper changes its body.
- [ ] **Step 3: Move the six tests** into `judge.rs` `mod tests`, unchanged except for imports.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib -- --list` and compare: the same total count, the six names now under `cli::boxes::judge::tests`. Run `scripts/with-slot.sh cargo test --lib cli::boxes` — expected: PASS.
- [ ] **Step 5: Commit** `refactor(boxes): the judge_box_with tests live in judge.rs`.

### Task 4: Split `anchor.rs` into `anchor/mod.rs` and `anchor/prepare.rs`

Facts: `src/librarian/lifecycle/anchor.rs` is 1017 lines. Lines 1 to 305 hold the targets, the hash and the text of a target. Lines 310 to 508 hold `PrepareError`, `prepare`, `prepare_one`, `literal`, `is_tracked` and `differs_from_head`. Tests start at line 510.

**Files:**
- Create: `src/librarian/lifecycle/anchor/prepare.rs`
- Move: `src/librarian/lifecycle/anchor.rs` to `src/librarian/lifecycle/anchor/mod.rs`
- Modify: `anchor/mod.rs`

**Interfaces:**
- Produces: `anchor::{prepare, PrepareError}` at the same paths as today, through `pub use prepare::{prepare, PrepareError};` in `anchor/mod.rs`. No caller changes.

- [ ] **Step 1: Check the callers first:** `grep -rn "lifecycle::anchor::" src tests | wc -l`; save the output. It must compile unchanged at the end.
- [ ] **Step 2: Use `git mv`** for `anchor.rs` to `anchor/mod.rs` so history follows.
- [ ] **Step 3: Move the prepare group** (lines 310 to 508 of the old file) into `prepare.rs`, with the tests that call `prepare` or build a `PrepareError`. Shared items (`Anchor`, `parse_target`, `target_text`, `hash_text`) stay in `mod.rs`; `prepare.rs` imports them with `super::`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo clippy --lib --tests --no-default-features -- -D warnings`, then `scripts/with-slot.sh cargo test --lib anchor` and `scripts/with-slot.sh cargo test --test cli_box anchor` — expected: clean and PASS, same test count as before the split.
- [ ] **Step 5: Commit** `refactor(anchor): prepare and its errors move to anchor/prepare.rs`.

## Integration

Rebase onto the `experiments` tip, run `./scripts/gate.sh` once, then `git merge --ff-only`. After the merge, the integrator closes the residual with one line per task and the commit SHAs.
