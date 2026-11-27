# Self-contained box, part 1: the code lives in the box — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Box verbs move from `.codescout/box/scripts/` into the box folders (`docs/boxes/<box>/<collection>/scripts/`, `docs/boxes/<box>/scripts/`, `docs/boxes/scripts/`), a box can have its own verbs, and the old place is refused after `codescout box migrate`.

**Architecture:** One constant change in `src/cli/boxes/names.rs` moves every verb lookup; `src/librarian/lifecycle/layout.rs` gains one filter so a `scripts/` folder is never read as a document; box verbs get their own lookup, run path and commit grouping beside the collection verbs; the existing `relayout` verb stage changes its target, and a CLI gate refuses the old place as the old `docs/trackers/` layout is refused today.

**Tech Stack:** Rust (the `codescout` binary, `src/cli/boxes/`, `src/librarian/lifecycle/`), Python 3 (the helper `src/cli/py/codescout.py`, the verbs, the Python light lane), git.

**Spec:** `docs/superpowers/specs/2026-11-27-self-contained-box-design.md` (approved 2026-11-27). Part 2 (the file contract and `hidden.sha256`) is a separate plan and depends on this one.

## Global Constraints

- Run `./scripts/gate.sh` before completing the work. In a linked worktree run targeted tests per task (`scripts/with-slot.sh cargo nextest run ...`) and the gate once at integration (`CLAUDE.md`, "Development Commands").
- One place for verbs: after Task 7 no command reads `.codescout/box/scripts/`; only `migrate` and the refusal name it (IRON LAW 1).
- The state stays at `.codescout/box/state/<box>/<collection>/`, regenerable and uncommitted. A box verb's state is `.codescout/box/state/<box>/.box/`.
- Key derivation does not change (the artifact identity work E7 owns it). A file below a `scripts/` folder gets no key.
- The verb rules of `.codescout/harness.md` "Add a verb" hold for every verb: no core name, one test, writes only through the door.
- `codescout box` is Unix only.
- Agent-facing text states the current situation only, with no history ("was moved", "formerly") (`CLAUDE.md`, "Prompt Surface Consistency").
- Release coupling: the commit that moves this repository's verbs (Task 2) changes where the installed binary must look. It reaches `experiments` only together with a release (`./scripts/rb.sh`, then `/mcp`) and a `post_notice` to the sessions of this repository (Task 9). Work in a linked worktree until then.
- Write every text of this repository in English.

## Review Focus

1. **A markdown file in a `scripts/` folder** (`README.md`, `PREREG.md` of `hold-ack-probe`): it must not become a document, and `scripts/readme.md` must not take the key `scripts`. Test in Task 1.
2. **A box with one collection where the box and the collection both have a verb `x`**: `codescout box <box> x` runs the box verb, `codescout box <box>/<coll> x` runs the collection verb, and `check` of the collection names the hiding. Test in Task 3.
3. **A box verb that creates entries in two collections with different commit modes** (`new-entries` and `batched`): each entry follows its own collection's mode, and a path outside the box is refused. Test in Task 3.
4. **`__pycache__/` under a new `scripts/` folder**: it lists no verb, makes no document and no "box missing" line. Test in Task 2.
5. **A `migrate` run that stops after the verb stage, then runs again**: the rerun finishes and moves nothing twice. Test in Task 6.

---

## File Structure

| File | Responsibility in this plan |
|---|---|
| `src/librarian/lifecycle/layout.rs` | `SCRIPTS_FOLDER`, `in_scripts_folder`, `is_box_support_path`; `place()` skips `scripts/` |
| `src/cli/boxes/names.rs` | `SCRIPTS_DIR` (new value), `OLD_SCRIPTS_DIR`, `scripts_rel`, box-verb lookup |
| `src/cli/boxes/run_verb.rs` | `run_box_verb_with`, the box-verb commit grouping |
| `src/cli/boxes/mod.rs`, `src/cli/boxes/on_box.rs` | dispatch: box verb first at a box key; the old-place gate |
| `src/cli/boxes/open.rs` | `box verbs:` line; `missing_boxes` walks the state folder only |
| `src/cli/boxes/check.rs` | drop the "move helper scripts" note; report a box verb that hides a collection verb |
| `src/cli/boxes/root.rs` | root problems at the new root-scripts place |
| `src/cli/boxes/end.rs` | `end` leaves `scripts/` in place, removes the state |
| `src/cli/boxes/new.rs`, `src/cli/boxes/templates.rs` | template bundle shape `scripts/<verb>.py`; `RESERVED_KEYS` |
| `src/cli/boxes/migrate.rs`, `src/librarian/lifecycle/relayout.rs` | the verb stage moves verbs into the box folders |
| `src/cli/py/codescout.py` | `collection=` on the writing calls; `collection()` is `None` for a box verb |
| `scripts/python-tests.py`, `tests/test_box_verbs_*.py`, `tests/test_python_runner.py`, `tests/test_py_helper_module.py` | the new paths |
| `tests/cli_box.rs` | fixture helpers at the new paths; new integration tests |
| `.codescout/harness.md`, `src/cli/boxes/skeleton/root-index.md`, `src/main.rs`, `src/cli/boxes/core.rs` | agent text |

---

### Task 1: A `scripts/` folder is never a document

**Files:**
- Modify: `src/librarian/lifecycle/layout.rs:120-198` (`place`, beside `entry_files_of`)
- Modify: the seven callers of `entry_files_of` that skip entry files: `src/librarian/lifecycle/scan.rs:165`, `src/librarian/lifecycle/scan.rs:205`, `src/librarian/derived/scan.rs:241`, `src/cli/key_gate.rs:106`, `src/librarian/lifecycle/timeline/load.rs:139`, `src/librarian/tools/mv.rs:281`, `src/cli/boxes/commit.rs:208`; and `src/librarian/lifecycle/relayout.rs:328-333`
- Modify: `src/cli/boxes/new.rs:34-44` (`RESERVED_KEYS`: add `"scripts"`)
- Test: `src/librarian/lifecycle/layout.rs` (mod tests), `tests/cli_box.rs`

**Interfaces:**
- Produces: `pub const SCRIPTS_FOLDER: &str = "scripts";` in `layout.rs`.
- Produces: `pub fn in_scripts_folder(rel_path: &str) -> bool`: true for a path below `docs/boxes/scripts/`, `docs/boxes/<box>/scripts/` or `docs/boxes/<box>/<collection>/scripts/`, with at least one segment after `scripts`.
- Produces: `pub fn is_box_support_path(rel_path: &str) -> bool` = `entry_files_of(rel_path).is_some() || in_scripts_folder(rel_path)`. Every caller that skipped entry files now calls this.

- [ ] **Step 1: Write the failing tests** in `layout.rs` mod tests:

```rust
#[test]
fn place_skips_the_scripts_folders_of_the_root_a_box_and_a_collection() {
    for p in [
        "docs/boxes/scripts/measure.py",
        "docs/boxes/scripts/tests/test_measure.py",
        "docs/boxes/eval/scripts/score.py",
        "docs/boxes/eval/scripts/README.md",
        "docs/boxes/eval/cases/scripts/check.py",
        "docs/boxes/eval/cases/scripts/readme.md",
        "docs/boxes/eval/cases/scripts/prompts/one.md",
    ] {
        assert!(in_scripts_folder(p), "{p}");
        assert_eq!(place(p), None, "{p}");
    }
    assert!(!in_scripts_folder("docs/boxes/eval/cases/2026-11-27-a.md"));
    assert!(!in_scripts_folder("docs/boxes/eval/scripts")); // the folder itself, no file
}
```

and in `tests/cli_box.rs`:

```rust
#[test]
fn a_markdown_file_in_a_scripts_folder_is_no_document_and_takes_no_key() {
    // fixture: one box `eval` with collection `cases`; write
    // docs/boxes/eval/cases/scripts/readme.md and docs/boxes/eval/scripts/README.md, commit.
    // `codescout box eval/cases check` exits 0 and its output does not contain "scripts";
    // `codescout call doc '{"action":"get","id":"scripts"}'` is refused as unknown.
}

#[test]
fn a_box_or_a_collection_named_scripts_is_refused() {
    // `codescout box new worklog scripts/x --title T` and `... worklog x/scripts ...` exit 2,
    // and the output names `scripts` as reserved.
}
```

- [ ] **Step 2: Run and see them fail.** Run: `scripts/with-slot.sh cargo nextest run -p codescout place_skips_the_scripts a_markdown_file_in_a_scripts a_box_or_a_collection_named_scripts`. Expected: FAIL (`in_scripts_folder` undefined).

- [ ] **Step 3: Implement** `SCRIPTS_FOLDER`, `in_scripts_folder`, `is_box_support_path` in `layout.rs`; in `place()` return `None` when `in_scripts_folder(rel_path)` (next to the `entry_files_of` early return). Replace `entry_files_of(..).is_some()` with `is_box_support_path(..)` at each caller listed above where the call decides "skip this file"; leave callers that read the `EntryFilesPath` fields unchanged. In `relayout.rs:328-333` accept `scripts/` beside `files/` and `.hidden/`. Add `"scripts"` to `RESERVED_KEYS` and extend its doc comment with the reason (a box folder holds its collections and its `scripts/` folder).

- [ ] **Step 4: Run the tests and see them pass**, plus `place_skips_the_files_and_hidden_folders_of_a_collection` and `misplaced_files_under_docs_boxes_are_errors`. Expected: PASS.

- [ ] **Step 5: Commit** `feat(boxes): a scripts/ folder of the root, a box or a collection is never a document; scripts is a reserved key`.

---

### Task 2: Collection and root verbs live in the box folders

This task moves the lookup and this repository's own verbs in one commit, so the gate stays green.

**Files:**
- Modify: `src/cli/boxes/names.rs:23-27, 82-92` (`SCRIPTS_DIR`, `scripts_rel`)
- Modify: `src/cli/boxes/open.rs:666-700` (`ROOT_VERB_TESTS_DIR`, `missing_boxes`)
- Modify: `src/cli/boxes/check.rs:352-365` (remove the "Move helper scripts" note)
- Modify: `src/cli/boxes/root.rs:340-376` (`root_problems`)
- Modify: `src/cli/boxes/end.rs:420-462` (`release_folders`)
- Move (`git mv`): `.codescout/box/scripts/<box>/<collection>/*` → `docs/boxes/<box>/<collection>/scripts/`; `.codescout/box/scripts/{measure,repoint}.py` and `.codescout/box/scripts/tests/` → `docs/boxes/scripts/`
- Modify: `scripts/python-tests.py:24-29`, `tests/test_box_verbs_have_tests.py:23-54`, `tests/test_box_verbs_write_only_through_the_door.py:21,112-121`, `tests/test_python_runner.py:81-99`
- Modify: `tests/cli_box.rs` helpers `box_with_verb` L241-253, `verb_at` L405-409, `runtime_box` L8467, the literal writes L189, L741-746, L1102, the root-script folders L2494, L8125, L8827, L9345, L9552, L11327, L12238; `src/cli/boxes/mod.rs` test helper `Repo::write` (L1543-1739); `src/cli/boxes/core.rs` `repo_with_script` L363, L714
- Test: `src/cli/boxes/names.rs` (`the_box_folders_derive_from_one_constant` L448), `tests/cli_box.rs`

**Interfaces:**
- Produces: `pub const SCRIPTS_DIR: &str = "docs/boxes/scripts";` (the root verbs) and `pub const OLD_SCRIPTS_DIR: &str = ".codescout/box/scripts";` (used only by Task 6 and Task 7).
- Produces: `scripts_rel(Some(a))` = `format!("{}/{SCRIPTS_FOLDER}", a.dir())`; `scripts_rel(None)` and the root ledger = `SCRIPTS_DIR`. `scripts_dir`, `script`, `verbs`, `shadowed` keep their signatures.
- Consumes: `SCRIPTS_FOLDER` (Task 1).

- [ ] **Step 1: Write the failing tests:**

```rust
// names.rs
#[test]
fn a_collection_verb_lives_in_the_scripts_folder_of_its_collection() {
    let a = Address { box_key: key("quality"), collection: key("bugs") };
    assert_eq!(scripts_rel(Some(&a)), "docs/boxes/quality/bugs/scripts");
    assert_eq!(scripts_rel(None), "docs/boxes/scripts");
    assert_eq!(scripts_rel(Some(&root_ledger_address())), "docs/boxes/scripts");
}
```

```rust
// cli_box.rs
#[test]
fn a_verb_in_the_scripts_folder_of_its_collection_runs_and_pycache_is_no_verb() {
    // box l/l; write docs/boxes/l/l/scripts/hello.py (prints its CODESCOUT_BOX_KEY) and
    // docs/boxes/l/l/scripts/__pycache__/hello.cpython-314.pyc; commit.
    // `codescout box l/l hello` prints "l/l"; `codescout box l/l` lists `hello` once under
    // own verbs; `codescout box` prints no "box missing" line.
}

#[test]
fn end_leaves_the_scripts_folder_and_removes_the_state() {
    // a stream with every entry terminal and a verb in its scripts/; after `end`,
    // docs/boxes/<b>/<c>/scripts/<verb>.py exists and .codescout/box/state/<b>/<c>/ does not.
}

#[test]
fn a_scripts_folder_in_the_root_ledger_folder_never_runs_and_check_says_so() {
    // write docs/boxes/runtime/runtime/scripts/x.py; `codescout box check` names that folder as
    // "a folder of scripts that never run" and points at docs/boxes/scripts/.
}
```

- [ ] **Step 2: Run them and see them fail.** Expected: FAIL (old paths).

- [ ] **Step 3: Implement.** Change the constants and `scripts_rel`. `missing_boxes` walks `STATE_DIR` only and skips `BATCH_DIR` and every `.box` folder; delete `ROOT_VERB_TESTS_DIR`. Delete the note at `check.rs:352-365` (a file under `scripts/` is no placement problem after Task 1). In `root_problems` report `docs/boxes/runtime/runtime/scripts/` (was `{SCRIPTS}/runtime/runtime/`) and `docs/boxes/scripts/<name>.py never runs: the box <name> has its name`. In `release_folders` stop removing the verb folder: `end` moves no file of the box folder; it removes the state folder only. Update the docstring of `end` in `core.rs:59`.

- [ ] **Step 4: Move this repository's verbs** with `git mv` (10 collection verbs with their `tests/`, `measure.py`, `repoint.py`, `tests/`). Remove `.codescout/box/scripts/` when it is empty (ignore `__pycache__/`, which git ignores). `tests/test_repoint.py` uses `parents[4]`; confirm it still resolves to the repository root at `docs/boxes/scripts/tests/`.

- [ ] **Step 5: Point the Python lane and the Python tests at the new paths.** `scripts/python-tests.py` globs `docs/boxes/scripts/tests/test_*.py` and `docs/boxes/*/*/scripts/tests/test_*.py` (box verbs: `docs/boxes/*/scripts/tests/test_*.py`, used from Task 3). `tests/test_box_verbs_have_tests.py` scans the same three folder shapes and updates `KNOWN_VERBS`; `tests/test_box_verbs_write_only_through_the_door.py` scans them too. `tests/test_python_runner.py::test_the_light_lane_collects_a_test_inside_a_box` builds its fixture at `docs/boxes/k/j/scripts/tests/test_check.py`.

- [ ] **Step 6: Update the Rust fixture helpers and literals** listed under Files to the new paths. Keep the helper names; only the path changes.

- [ ] **Step 7: Run** `scripts/with-slot.sh cargo nextest run -p codescout` and `python3 ./scripts/python-tests.py --lane light`. Expected: PASS, and `codescout box frictions note --help` (built binary: `target/.../codescout`) prints the docstring of `note.py`.

- [ ] **Step 8: Commit** `feat(boxes): verbs live in the scripts/ folder of their collection, root verbs in docs/boxes/scripts/` with every moved path.

---

### Task 3: A box has its own verbs

**Files:**
- Modify: `src/cli/boxes/names.rs` (box-verb lookup)
- Modify: `src/cli/boxes/run_verb.rs:150-216, 350-409` (run and commit)
- Modify: `src/cli/boxes/mod.rs` (the dispatch of `codescout box <key> <verb>`, the caller of `aim()` and `on_box::route`), `src/cli/boxes/names.rs:259-288` (`aim`), `src/cli/boxes/on_box.rs:155-223`
- Modify: `src/cli/boxes/open.rs:168-428` (`open_box`, `open_whole_box`)
- Modify: `src/cli/boxes/check.rs:285-477` (`findings`, `render_text`)
- Test: `tests/cli_box.rs`, `src/cli/boxes/names.rs`

**Interfaces:**
- Consumes: `SCRIPTS_FOLDER` (Task 1), `script`, `verbs`, `Verb` (`names.rs`).
- Produces (`names.rs`):
  - `pub fn box_scripts_dir(root: &Path, box_key: &Key) -> PathBuf` = `docs/boxes/<box>/scripts`
  - `pub fn box_script(root: &Path, box_key: &Key, name: &str) -> Option<Verb>` (same rules as `script`: no core name, `check` is not a box verb)
  - `pub fn box_verbs(root: &Path, box_key: &Key) -> Vec<Verb>`
  - `pub fn box_state_dir(root: &Path, box_key: &Key) -> PathBuf` = `.codescout/box/state/<box>/.box`
- Produces (`run_verb.rs`): `pub fn run_box_verb_with(exe: &Path, root: &Path, box_key: &Key, verb: &str, args: &[String], stdout: Sink) -> Result<VerbRun>`, and a commit entry point that mirrors `run_and_commit_to` for a box verb.
- Environment of a box verb: `CODESCOUT_BOX_KEY=<box>`, `CODESCOUT_BOX_DIR=docs/boxes/<box>`, `CODESCOUT_BOX_STATE=<box_state_dir>`, `CODESCOUT_BOX_CREATED` as for a collection verb.

- [ ] **Step 1: Write the failing tests** in `tests/cli_box.rs`:

```rust
#[test]
fn a_box_verb_runs_at_the_box_key_with_the_box_variables() {
    // box `eval` with collections `cases` and `stats`; docs/boxes/eval/scripts/score.py prints
    // CODESCOUT_BOX_KEY and CODESCOUT_BOX_DIR, with docs/boxes/eval/scripts/tests/test_score.py.
    // `codescout box eval score` prints "eval" and "docs/boxes/eval".
    // `codescout box eval` lists "box verbs:" with `score` and its docstring line.
}

#[test]
fn at_a_box_key_the_box_verb_comes_first_and_check_names_the_hidden_collection_verb() {
    // box `one` with one collection `c`; docs/boxes/one/scripts/x.py prints "box",
    // docs/boxes/one/c/scripts/x.py prints "collection".
    // `codescout box one x` prints "box"; `codescout box one/c x` prints "collection";
    // `codescout box one/c check` exits 1 and its text contains "x" and "codescout box one/c x".
}

#[test]
fn a_collection_verb_at_a_box_key_still_runs_when_the_box_has_no_verb_of_that_name() {
    // box `quality`-like: two collections, only `b` has `note.py`; `codescout box q note` runs it.
}

#[test]
fn a_box_verb_commits_each_entry_by_the_mode_of_its_collection_and_refuses_a_path_outside() {
    // box `eval`: `cases` (commit: new-entries), `stats` (commit: batched).
    // score.py calls codescout.doc.create for one entry in each (raw door call; Task 4 adds the
    // helper argument). After the run: the `cases` entry is in HEAD; the `stats` entry is a
    // pending batched record (`codescout box` shows `pending:`).
    // A second verb that writes docs/other/x.md: the run exits 1 and names the path outside the box.
}

#[test]
fn a_box_verb_with_a_core_name_never_runs_and_the_box_view_lists_it_as_shadowed() {}
```

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement the lookup** in `names.rs` (the four functions above). In `missing_boxes` the `.box` state folder is already skipped (Task 2).

- [ ] **Step 4: Implement the dispatch.** Where `codescout box <key> <verb>` resolves a key that is a box key (not an address), check `box_script(root, box_key, verb)` before `aim()` sends a one-collection box to its collection and before `on_box::route` calls `verb_home`. A box verb found → `run_box_verb_with`. Otherwise the current path runs unchanged.

- [ ] **Step 5: Implement the run and commit.** `run_box_verb_with` mirrors `run_verb_with` with the box environment; `before` is `files_in(root, "docs/boxes/<box>")`. The commit step reads each created path with `place()`, groups the paths by collection, and calls `record_or_commit` once per collection with a `Landing` (`src/cli/boxes/record.rs:80-91`) that carries that collection's `dir` and schema. A path that `place()` puts in no collection of this box is refused with the message `commit.rs` gives today for a path outside the box.

- [ ] **Step 6: Implement the views and the check.** `open_whole_box` prints `box verbs: <name>: <first docstring line>` (JSON key `box_verbs`) and `shadowed box scripts, never run: …`. The collection view of a one-collection box prints the same `box verbs:` line. `findings` of a collection adds `hidden by a box verb: <verb>` for a verb name that the box also has, and `render_text` prints `<verb>: the box verb runs at codescout box <box> <verb>; this one runs at codescout box <box>/<collection> <verb>`.

- [ ] **Step 7: Run the tests and see them pass**, plus `an_own_verb_runs_in_the_one_collection_that_has_it_and_two_refuse` (`on_box.rs` ~L470) and `json_view_keeps_its_keys` (`open.rs` ~L2460; add `box_verbs` to the expected keys).

- [ ] **Step 8: Commit** `feat(boxes): a box has its own verbs in docs/boxes/<box>/scripts/, found first at the box key`.

---

### Task 4: The helper writes to a named collection

**Files:**
- Modify: `src/cli/py/codescout.py:587-698` (`_Box`)
- Test: `tests/test_py_helper_module.py` (L359-375, L759-791)

**Interfaces:**
- Consumes: the box-verb environment (Task 3).
- Produces:
  - `codescout.box.collection() -> str | None`: `None` when `CODESCOUT_BOX_KEY` has no `/`.
  - `codescout.box.add(*, collection: str | None = None, **fields)`, `now(entry, text, *, collection=None)`, `edit(entry, old=None, new=None, *, title=None, fields=None, status=None, collection=None)`, `close(entry, status, text=None, *, collection=None)`.
  - The target address is `<box>/<collection>` when `collection` is given, else `CODESCOUT_BOX_KEY`. A box verb (no `/` in the key) that omits `collection` raises `ValueError("a box verb names its collection: codescout.box.add(collection=...)")` (the message names the called function).
  - `collection` must be a plain name; a value with `/` raises `ValueError` (a verb writes only in its own box).

- [ ] **Step 1: Write the failing tests:**

```python
def test_collection_is_none_for_a_box_verb(monkeypatch): ...  # key "eval" -> None
def test_a_box_verb_writes_to_the_collection_it_names(monkeypatch):
    # key "eval"; codescout.box.add(collection="stats", title="t")
    # -> argv contains "eval/stats" and "add"
def test_a_box_verb_that_names_no_collection_is_refused(monkeypatch):
    # key "eval"; add(title="t") raises ValueError naming "collection="
def test_a_collection_verb_may_name_a_sibling_collection(monkeypatch):
    # key "eval/cases"; add(collection="stats") -> "eval/stats"
def test_a_collection_with_a_slash_is_refused(monkeypatch):
    # add(collection="other/x") raises ValueError
```

Update `BOX_VARIABLES` (L359-363) to `/repo/docs/boxes/...` for `CODESCOUT_BOX_DIR`; the state stays `/repo/.codescout/box/state/...`.

- [ ] **Step 2: Run** `python3 -m pytest tests/test_py_helper_module.py -q`. Expected: FAIL.

- [ ] **Step 3: Implement** a private `_target(self, collection, verb_name) -> str` in `_Box` and use it in `_write`.

- [ ] **Step 4: Run again.** Expected: PASS. Then rewrite the `cases`/`stats` verb of Task 3's commit test to use `codescout.box.add(collection=...)` and run it. Expected: PASS.

- [ ] **Step 5: Commit** `feat(py): a box verb writes to the collection it names; collection() is None for a box verb`.

---

### Task 5: A template keeps its verbs in `scripts/`

**Files:**
- Modify: `src/cli/boxes/templates.rs:50-55, 324-452` (`BundleFile`, `read_bundle`, `list_bundle`, `check_verbs_and_tests`, `test_rel`, `verbs`)
- Modify: `src/cli/boxes/new.rs:64, 755-923, 995-1099` (`NEW_USAGE`, `bundle_dir`, `copy_bundle`, `make_box`)
- Move (`git mv`): `.codescout/box/templates/sprint/sweep.py` → `.codescout/box/templates/sprint/scripts/sweep.py`, `tests/test_sweep.py` → `scripts/tests/test_sweep.py`; update `.codescout/box/templates/sprint/readme.md:49`
- Modify: `scripts/python-tests.py` (template glob `*/scripts/tests/test_*.py`), `tests/test_python_runner.py:679-690`
- Test: `src/cli/boxes/templates.rs`, `src/cli/boxes/new.rs`, `tests/cli_box.rs` (`RECON_NOTE`/`RECON_TEST` L3134-4044)

**Interfaces:**
- Produces: a bundle is `readme.md` + `scripts/<verb>.py` + `scripts/tests/test_<verb>.py`; `BundleFile.rel` is `scripts/<verb>.py` or `scripts/tests/test_<verb>.py`; any other file under `scripts/` is copied too (the spec: `scripts/` may hold any file the verbs read); a `<verb>.py` at the bundle top is in `left_out` with the reason `verbs live in scripts/`.
- `copy_bundle` writes below the collection folder `docs/boxes/<box>/<collection>/`.

- [ ] **Step 1: Write the failing tests:** `read_bundle_takes_verbs_and_tests_from_scripts` (templates.rs), `a_verb_at_the_top_of_a_bundle_is_left_out_with_the_reason`, and in `cli_box.rs` `box_new_from_a_template_with_a_verb_makes_the_collection_with_its_scripts` (after `box new`, `docs/boxes/b/c/scripts/note.py` and `scripts/tests/test_note.py` exist, the collection readme exists, and `codescout box b/c note --help` prints the docstring). Keep `a_door_refusal_after_the_copy_leaves_nothing_behind` and change its expected paths.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement.** The door writes the collection readme into a folder that already holds `scripts/` from the copy; Task 1 makes `scripts/` invisible to placement, so confirm the door accepts it with the test of Step 1. If the door refuses a non-empty folder, write the readme before the copy and keep the rollback order of `make_box` (undo the copy, then name the readme it wrote).

- [ ] **Step 4: Run** the template and `new` tests and the Python light lane. Expected: PASS.

- [ ] **Step 5: Commit** `feat(boxes): a template keeps its verbs and tests in scripts/`.

---

### Task 6: `migrate` moves old verb folders into the box folders

**Files:**
- Modify: `src/librarian/lifecycle/relayout.rs:45, 187, 385-395` (`VERB_ROOTS`, `RelayoutPlan`, the verb-dir targets)
- Modify: `src/cli/boxes/migrate.rs:75-103, 194-310, 659-690, 734-990, 1159-1250, 1324` (`MIGRATE_USAGE`, `prepare`, `VerbMove`, `Work`, `apply`, `render`)
- Test: `src/cli/boxes/migrate.rs`, `src/librarian/lifecycle/relayout/tests.rs` (L1135, L1167), `tests/cli_box.rs` (L11386-12428)

**Interfaces:**
- Consumes: `OLD_SCRIPTS_DIR` (Task 2; `relayout.rs` keeps its own copy in `VERB_ROOTS[0]` because the library layer does not import the CLI).
- Produces: the verb stage moves, in both layouts:
  - `.codescout/box/scripts/<key>/` (old `docs/trackers` layout) and `.codescout/box/scripts/<box>/<key>/` (current layout) → `docs/boxes/<box>/<key>/scripts/`
  - `.codescout/box/scripts/*.py` and `.codescout/box/scripts/tests/` → `docs/boxes/scripts/`
  - the state folders as today (`.codescout/box/state/<key>` → `.codescout/box/state/<box>/<key>`).
- `codescout box migrate` on a repository that is already on `docs/boxes/` and has `.codescout/box/scripts/` plans the verb moves only (today it has nothing to do there).

- [ ] **Step 1: Write the failing tests:**
  - `migrate_moves_the_verbs_of_a_docs_boxes_repository_into_the_box_folders`: dry run lists each move; `--apply` moves them with `git mv` semantics (tracked files stay tracked); `.codescout/box/scripts/` is gone; a rerun reports nothing to do.
  - `a_verb_folder_whose_collection_is_gone_is_a_problem_and_nothing_moves`.
  - `a_run_stopped_after_the_verb_stage_is_finished_by_a_rerun` (extend `a_run_stopped_after_any_stage_is_finished_by_a_rerun` L1654).
  - `the_root_ledger_keeps_its_verbs_at_the_root_and_moves_its_state` (update L1167: the root ledger's verbs go to `docs/boxes/scripts/`).
  - A `__pycache__/` folder under an old verb folder is not moved and is no problem.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement** the new targets in `relayout.rs` and the planning of verb moves in `prepare` when no tracker folder moves. Keep the two-phase move through `.migrating` (`STAGING` L69). Update `MIGRATE_USAGE` and `render`.

- [ ] **Step 4: Run** the migrate and relayout tests. Expected: PASS.

- [ ] **Step 5: Commit** `feat(boxes): migrate moves the verbs of the old place into the box folders`.

---

### Task 7: The old place is refused, and `tests` is a free key

**Files:**
- Modify: `src/cli/boxes/mod.rs:147-171` (`runs_on_the_old_layout`, `old_layout_refusal`, the call at ~L1122)
- Modify: `src/cli/boxes/run_verb.rs:175` (drop `old_place_pointer(root, SCRIPTS_DIR)`)
- Modify: `src/cli/boxes/new.rs:26-44` (`RESERVED_KEYS`: remove `"tests"`, update the doc comment)
- Test: `src/cli/boxes/mod.rs`, `tests/cli_box.rs`

**Interfaces:**
- Produces: `fn old_verb_place(root: &Path) -> Vec<String>`: the files below `.codescout/box/scripts/`, `__pycache__/` ignored, sorted.
- Produces the refusal text (exit 2, every box command except `migrate` and `help`):
  `NOT DONE — the verbs use the old place (.codescout/box/scripts/); run codescout box migrate (a dry run) first` followed by the count and the first file, as `migrate::refusal_text` (L123-129) does for the old layout.

- [ ] **Step 1: Write the failing tests:**
  - `a_verb_at_the_old_place_refuses_every_box_command_until_migrate` (`codescout box`, `codescout box l/l list`, `codescout box l/l hello` exit 2 with the text above; `codescout box migrate` and `codescout box help` run).
  - `only_bytecode_at_the_old_place_is_not_refused`.
  - `a_collection_named_tests_can_be_made_opened_and_checked_clean` (`box new worklog x/tests`, `codescout box x/tests`, `codescout box x/tests check` exit 0; `codescout box` shows no "unreachable" line). If `check` still reports `the box tests is unreachable`, find the producer (`names_a_box` / `live_keys`, `names.rs:234`) and make it pass.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement** the gate beside `old_layout_refusal`, and remove `"tests"`.

- [ ] **Step 4: Run** `scripts/with-slot.sh cargo nextest run -p codescout` and the Python light lane. Expected: PASS.

- [ ] **Step 5: Commit** `feat(boxes): the old verb place is refused until migrate; tests is no longer a reserved key`.

---

### Task 8: Agent text and citations name the new place

**Files:**
- Modify: `.codescout/harness.md` (L15, L38, L43, L51-57, L63: "What is committed", "Making a box", "Add a verb", "Commit, check")
- Modify: `src/cli/boxes/skeleton/root-index.md` (L15, L28), `src/main.rs` (clap help L218, L229, L249, L261), `src/cli/boxes/core.rs:59`, `src/cli/boxes/new.rs:64` (`NEW_USAGE`), `src/cli/boxes/migrate.rs:77` (`MIGRATE_USAGE`, if Task 6 left it)
- Modify: `tests/test_hint_channel_hook.py`, `tools/hint-channel-eval/{hook.py,run.py}`, `scripts/repoint_files.py`, `scripts/audit-doc-refs-baseline.txt` where they name `.codescout/box/scripts`
- Test: `src/prompts/mod.rs:2182` (the scripting guide does not name the old path) and the tests of the skeleton

**Interfaces:**
- Consumes: the final paths of Tasks 2-7.

- [ ] **Step 1: Rewrite the harness sections.** "What is committed": `docs/boxes/scripts/` for root verbs, `docs/boxes/<box>/scripts/` for box verbs, `docs/boxes/<box>/<collection>/scripts/` for collection verbs; state unchanged. "Add a verb": the three places, `codescout.box.add(collection=...)` for a box verb, the test path `scripts/tests/test_<verb>.py`. "Making a box": a template is `readme.md` + `scripts/`. Present tense only.

- [ ] **Step 2: Rewrite the CLI and skeleton text** listed under Files.

- [ ] **Step 3: Repoint the other files.** Run `scripts/repoint_files.py` as a dry run for `.codescout/box/scripts/` → the new paths, read the list, then apply it. Dated records (specs, plans, bug and box entries) keep their old text: they record history.

- [ ] **Step 4: Check the done-condition.** Run: `git grep -n '\.codescout/box/scripts' -- src tests scripts tools .codescout ':!docs'`. Expected: hits only in `OLD_SCRIPTS_DIR`, `VERB_ROOTS`, `old_verb_place`, the refusal text, the migrate code and their tests. Check `src/prompts/README.md` for whether a touched file is a prompt surface that needs `ONBOARDING_VERSION`; bump it only if the onboarding slice or `builders.rs` changed.

- [ ] **Step 5: Run** the skeleton and prompt tests. Expected: PASS.

- [ ] **Step 6: Commit** `docs(harness): verbs live in the scripts/ folders of the boxes`.

---

### Task 9: Integration, release and the other repositories

**Files:** no new code in this repository. Other repositories: `../claude-plugins` (`.codescout/harness.md`, `scripts/sync-frictions-box.sh:3,10,11`, `tests/test-frictions-box.sh:9-32`, `docs/boxes/patterns/patterns/2026-11-24-a-hook-that-steers-an-agent-lets-the-call-run-and-attaches.md:12,44`), `../claude-plugins-regroup-experiment`.

- [ ] **Step 1: Run the gate** `./scripts/gate.sh` on the integrated branch. Expected: green.

- [ ] **Step 2: Merge and release.** Merge to `experiments` as `docs/RELEASE.md` says, then `./scripts/rb.sh`, then `/mcp`. Post `post_notice` (title: "Box verbs moved to docs/boxes/**/scripts/; run codescout box migrate in every repository with verbs"; body: the three new places, the refusal, the `migrate` command; refs: the merge SHA, this plan).

- [ ] **Step 3: Migrate `../claude-plugins`.** `codescout box --project ../claude-plugins migrate` (dry run), read it, then `--apply`. Update `scripts/sync-frictions-box.sh` and `tests/test-frictions-box.sh` to `docs/boxes/frictions/frictions/scripts/`, and the harness text of that repository. Run its tests (`tests/test-frictions-box.sh`). Commit there by pathspec. Ask the operator before any push.

- [ ] **Step 4: Migrate `../claude-plugins-regroup-experiment`** the same way, or record in the commit message of Step 3 why it is left (an experiment checkout).

- [ ] **Step 5: Confirm** in this repository: `codescout box frictions note --help` and `codescout box quality/bugs provenance --help` print their docstrings with the released binary, and `codescout box` shows no `box missing:` line and no refusal.
