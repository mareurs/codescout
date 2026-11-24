# The box skeleton is made by the first `codescout box` call: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The bare `codescout box` call makes the root index `.codescout/harness.md` and the root ledger `runtime` when they are missing, says so in `skeleton:` lines, commits nothing.

**Architecture:** A step `skeleton::ensure` runs in `run` (`src/cli/boxes/mod.rs`) before the call, beside `pending::sweep`. It reuses `make` (split into `make_box` and a renderer) for the ledger and writes a built-in index text with `create_new`. Its lines are attached after the view like the sweep lines.

**Tech Stack:** Rust, `cargo test`, the `cli_box` integration tests (`tests/cli_box.rs`).

**Spec:** `docs/superpowers/specs/2026-11-24-box-skeleton-first-call-design.md` (amended in the same commit as this plan: lines follow the view, a linked worktree makes nothing, the whitelist line is `!/<made path>`).

## Global Constraints

- Trigger: a call with no key, no verb, no `--help`, in the repository of the call (`--project` included). No other call runs the step (`help`, `new`, `add`, `check`, `box <key>`, `flush` make nothing).
- The step never overwrites a file, never commits, never edits `.gitignore`, and never changes the exit code or the view of a call because a part could not be made.
- The index is built in (`include_str!`), generic, at most 2200 bytes, and names no codescout-only path (`src/`, `tests/test_`).
- Lines start with `skeleton: `. JSON: the same lines in a `skeleton` array of the one JSON object. No new verb, mode, flag, template or guide.
- In a linked worktree (`crate::util::path_security::is_linked_worktree`) the step makes nothing; one line names the main checkout (`worktree_main_root`).
- Agent-facing text states the current situation, with no history. Repository text is English.
- Run the targeted tests with `scripts/with-slot.sh cargo test --no-default-features ...`; the gate runs once at integration.

## Review Focus

- Two bare calls at once: both exit 0, the files exist once, `codescout box check` is clean.
- An existing index, whatever its bytes (even empty), stays as it is.
- A checkout where `docs` is a regular file: the ledger is refused, the view still prints with exit 0, and the old `runtime: none; make it with: ...` line stays.
- `--json` stays one JSON object.
- `--project <other repo>` makes the skeleton in that repository, not in the current directory.

---

### Task 1: Split `make` into `make_box` and a renderer

**Files:**
- Modify: `src/cli/boxes/new.rs` (`make`, around line 794)
- Test: the existing `new_*` tests of `tests/cli_box.rs` and the unit tests of `new.rs` (no new test: the change keeps behavior)

**Interfaces:**
- Produces: `pub(super) struct Made { pub root: PathBuf, pub rel_path: String, pub key: String, pub name: String, pub written: Vec<String>, pub verbs: Vec<String>, pub notes: Vec<String>, pub also_commit: Vec<String> }` and `pub(super) async fn make_box(args: &BoxArgs, cwd: &Path, json: bool) -> Result<Made, Refusal>`. `make` becomes `make_box` followed by the rendering of the answer, byte for byte as today.

- [ ] **Step 1:** Run `scripts/with-slot.sh cargo test --no-default-features --test cli_box new_` and `... --lib cli::boxes::new` and note the passing counts.
- [ ] **Step 2:** Move everything of `make` up to and including the computation of `written`, `verbs`, `notes` and `also_commit` into `make_box`; move the text and JSON rendering into `render_made(made: &Made, cwd: &Path, json: bool) -> Outcome`; `make` calls both. `from_root` is computed in the renderer from `made.root` and `cwd`.
- [ ] **Step 3:** Run the same two commands. Expected: the same counts, all pass.
- [ ] **Step 4:** Commit by pathspec: `refactor(box): make is split into make_box and its answer`.

---

### Task 2: `root_ledger_is_missing`, the built-in index and `skeleton::ensure`

**Files:**
- Modify: `src/cli/boxes/open.rs` (add beside `runtime`, around line 560), `src/cli/boxes/mod.rs` (`mod skeleton;`)
- Create: `src/cli/boxes/skeleton.rs`, `src/cli/boxes/skeleton/harness.md`
- Test: unit tests in `skeleton.rs` and in `open.rs`

**Interfaces:**
- Consumes: `new::make_box`, `new::Made` (Task 1); `open::ROOT_INDEX`; `new::ROOT_LEDGER`; `super::project_root(args, cwd)`; `crate::util::path_security::{is_linked_worktree, worktree_main_root}`; `quoted_root` as `make` uses it for the commit lines.
- Produces: `pub(super) fn root_ledger_is_missing(root: &Path) -> bool` in `open.rs`; `pub(super) async fn ensure(args: &BoxArgs, cwd: &Path) -> Vec<String>` in `skeleton.rs`.

- [ ] **Step 1: Write the failing tests.** In `open.rs` tests: `root_ledger_is_missing` is true for an empty repository, false when `docs/trackers/ledgers/runtime/readme.md` is a ledger, and false when the ledger sits under `docs/trackers/ledgers/archive/runtime/` (the view calls that `Broken`, and a make would be refused). In `skeleton.rs` tests: `is_bare_view` is true for no key and no verb, false for a key, a verb, `help`, or `new`; the index text is at most 2200 bytes, contains `codescout box help` and `codescout box new`, and contains neither `src/` nor `tests/test_`; `make_index` writes the text into an empty repository and returns `Ok(true)`; with an existing file of any bytes it returns `Ok(false)` and leaves the bytes (a zero-byte file included); `ignored_lines` names a path that `git check-ignore` reports and gives `!/<path>`, and names nothing for a tracked-able path.
- [ ] **Step 2:** Run them; expected: compile failure or FAIL.
- [ ] **Step 3: Implement** `root_ledger_is_missing(root) -> bool` with `load_collection_lenient(root, ROOT_LEDGER)` returning `NotFound` or `BadKey` and `archived_runtime(root)` being `None` (it must not build the hot view).
- [ ] **Step 4: Write `skeleton/harness.md`.** A first paragraph of the same shape as the codescout index (what the harness is; `codescout box` is the entry point), then: what is committed (`memories/`, `box/scripts/`, `box/templates/`, `system-prompt.md`, the configuration files) and what is not (`box/state/`, databases, logs); how to make a box (`codescout box new` lists the templates; a template is a folder with a `readme.md`); where a verb and its test go (`.codescout/box/scripts/<key>/<verb>.py`, `.../tests/test_<verb>.py`); a pointer to `codescout box help` for the verbs and to `codescout box <key>` for a box; one sentence on safety (a verb runs with the user's rights). Four to six short sections, English, STE-clean sentences.
- [ ] **Step 5: Implement `skeleton.rs`.** `ensure(args, cwd)`: return `Vec::new()` unless `is_bare_view(args)`; resolve the root with `project_root` (an error returns an empty vector); in a linked worktree return the one line `skeleton: this is a linked worktree of <main>; run codescout box there to make the missing parts` when a part is missing, else empty; find what is missing (index file absent; `root_ledger_is_missing`); return empty when nothing is. Make the index with `OpenOptions::new().write(true).create_new(true)` after `create_dir_all(.codescout)`; `AlreadyExists` counts as made by someone else (silent). Make the ledger with `make_box` on synthesized `BoxArgs { key: Some("new"), verb: Some("runtime"), args: ["--title", "Runtime"], project: args.project.clone(), json: false, help: false, root_form: false }`; on a refusal, re-check `root_ledger_is_missing`: when it is no longer missing, stay silent, else one line `skeleton: the root ledger was not made: <reason on one line>`. A failed index write gives `skeleton: the index .codescout/harness.md was not made: <reason>`. When something was made, add `skeleton: made <paths joined by ", ">`, then the commit lines of `make` (`skeleton: git add -- <paths>` and `skeleton: git commit -m "docs: the box skeleton" -- <paths>`, with `git -C <root>` when the call is not from the root), then one `skeleton: .gitignore ignores <path>; add the line !/<path>` for each made path that `git check-ignore -q <path>` reports.
- [ ] **Step 6:** Run `scripts/with-slot.sh cargo test --no-default-features --lib cli::boxes::skeleton` and `--lib cli::boxes::open`. Expected: PASS.
- [ ] **Step 7:** Commit by pathspec: `feat(box): the skeleton step: the built-in index and ensure`.

---

### Task 3: Wire the step into `run` and prove it through the binary

**Files:**
- Modify: `src/cli/boxes/mod.rs` (`run`, line 908), `src/cli/boxes/pending.rs` (`attach`, line 316), `.codescout/harness.md`, the module doc of `mod.rs`
- Test: `tests/cli_box.rs`

**Interfaces:**
- Consumes: `skeleton::ensure` (Task 2).
- Produces: `pending::attach_lines(args: &BoxArgs, out: &mut Outcome, key: &str, lines: &[String])`; `attach` calls it with `"sweep"`; `run` calls it with `"skeleton"`.

- [ ] **Step 1: Write the failing tests** in `tests/cli_box.rs`, each with a `// mutation:` comment naming the guard to remove. All use `repo_fixture()` unless noted:
  - `the_first_bare_call_makes_the_skeleton_and_the_second_call_says_nothing`: the first stdout has `skeleton: made .codescout/harness.md, docs/trackers/ledgers/runtime/readme.md`, a `git add` line and a `git commit` line; the files exist; the view shows no `is missing` and no `runtime: none`; the second call prints no `skeleton:` line.
  - `an_existing_index_is_never_touched`: write `.codescout/harness.md` with the bytes `mine\n` (and a second case with zero bytes); after a bare call the bytes are the same and only the ledger line appears.
  - `a_repository_with_a_box_and_no_root_ledger_gets_the_ledger_only`.
  - `a_linked_worktree_makes_nothing_and_names_the_main_checkout`: `git worktree add -q <wt>` as the test at line 6797 does; run the bare call in `<wt>`; exit 0, one `skeleton:` line naming the main checkout, no `.codescout/harness.md` in `<wt>`.
  - `a_refused_ledger_leaves_the_view_and_the_old_line`: write `docs` as a regular file; exit 0; a line `skeleton: the root ledger was not made:`; the view still says `runtime: none; make it with: codescout box new runtime --title Runtime`.
  - `a_gitignored_index_is_named_with_its_whitelist_line_and_the_gitignore_is_unchanged`: `.gitignore` holds `/.codescout/*`; the line `skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md` prints; the `.gitignore` bytes are the same.
  - `only_the_bare_call_makes_the_skeleton`: after `help`, `new` (no template), `check`, `add` with a bad argument, `frictions`-style `<key>` view and `flush`, neither file exists.
  - `the_json_view_carries_the_skeleton_lines_in_one_object`: `--json` is one object with a `skeleton` array.
  - `project_makes_the_skeleton_in_the_named_repository`: run from a second directory with `--project <repo>`; the files appear in `<repo>` only.
  - `two_bare_calls_at_once_leave_one_valid_skeleton`: two `Command`s spawned together in `std::thread::scope`; both exit 0; both files exist; `codescout box check` prints `no findings`.
- [ ] **Step 2:** Run `scripts/with-slot.sh cargo test --no-default-features --test cli_box skeleton` (name the tests with the word `skeleton` or `first_bare`); expected: FAIL.
- [ ] **Step 3: Implement.** Split `attach` into `attach_lines(args, out, key, lines)` (the body of `attach` with the JSON key as a parameter); in `run`, after `moved`, compute `let skeleton_lines = skeleton::ensure(&args, &cwd).await;` before `pending::sweep`, and after `pending::attach(&args, &mut done.outcome, &sweep_lines)` call `pending::attach_lines(&args, &mut done.outcome, "skeleton", &skeleton_lines)`.
- [ ] **Step 4:** Run the new tests; expected: PASS.
- [ ] **Step 5: Repoint the old tests.** Run `scripts/with-slot.sh cargo test --no-default-features --test cli_box`. The 14 bare calls of that file (lines 124, 164, 1631, 6589, 6895 to 7136, 8361, 8365) may now see `skeleton:` lines. For each failure, give the fixture the skeleton with a helper `with_skeleton(fx: &Fixture)` (it writes `.codescout/harness.md` and the runtime ledger readme through `codescout box new runtime` in a real repository fixture) instead of weakening the assertion; name each repointed test in the report.
- [ ] **Step 6:** Add one sentence to the section "Making a box" of `.codescout/harness.md`: `The first bare \`codescout box\` call of a repository makes the index and the root ledger when they are missing, and prints the commit line.` Add the same fact to the module doc of `mod.rs`. Run `scripts/with-slot.sh cargo test --no-default-features --lib cli::boxes::core` (it reads the harness).
- [ ] **Step 7:** Mutation probes: for each test of Step 1 remove its named guard and see the test fail, then restore. Report the list.
- [ ] **Step 8:** Commit by pathspec: `feat(box): the first bare codescout box call makes the skeleton`.

---

### Task 4: The record

**Files:**
- Modify: the bug entry `docs/trackers/ledgers/bugs/2026-11-24-release-gap-a-repository-that-adopts-boxes-cannot-get.md` (through `codescout box bugs`)

- [ ] **Step 1:** After the merge, set the entry `fixed` with `codescout box bugs provenance <entry> <sha>` and a `## Fix provenance` section; set `Tests added` to the names of Task 3. The controller does this, not the implementer.
