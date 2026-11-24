# Box Template Bundles Implementation Plan (part 1: codescout)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A box template becomes a folder bundle (readme, verbs, their tests, a version) that `codescout box new` reads by name or by path and copies into the repository, so a skill or a person can bring a whole box.

**Architecture:** `templates.rs` reads a bundle folder into `Template` (now with `version` and `files`); built-ins become embedded folders of the same format. `new.rs` resolves a name or a path, checks everything, copies the files as plain files, then writes the readme through the `doc` door last and undoes the copies if the door refuses. Verb tests move from `tests/` into `.codescout/scripts/<key>/tests/`, which is where a bundle puts them.

**Tech Stack:** Rust (codescout CLI), Python verbs and pytest, the `doc` door.

**Spec:** `docs/superpowers/specs/2026-11-24-box-template-bundles-design.md`

**Where to run it:** a linked worktree (superpowers:using-git-worktrees). Targeted tests per task with `scripts/with-slot.sh`; `./scripts/gate.sh` once at integration (CLAUDE.md, "Development Commands").

## Global Constraints

- A bundle is `<name>/readme.md`, `<name>/<verb>.py`, `<name>/tests/test_<verb>.py`; the bundle's name is its folder name, and it must be a key (`Key::parse`).
- `version` is a positive integer in the readme frontmatter; absent, it is 1 and the `box new` answer says so in one line.
- The box readme records `template: <name>` and `template_version: <n>`.
- A copied verb lands at `.codescout/scripts/<key>/<verb>.py`, its test at `.codescout/scripts/<key>/tests/test_<verb>.py`. A root verb's test is `.codescout/scripts/tests/test_<verb>.py`.
- A test finds its verb at `Path(__file__).parent.parent / "<verb>.py"` and its key at `Path(__file__).parent.parent.name`; it starts no binary (a fake `codescout` module, as `tests/test_box_frictions_note.py` does).
- The folder is the one template format: a `<name>.md` in `.codescout/templates/` is broken, with the remedy "move it to `<name>/readme.md`".
- Codescout never scans a folder outside the repository for templates; a path is read only when `box new` is given it.
- Every refusal names its remedy after a semicolon (the style of `src/cli/boxes/new.rs`).
- Agent-facing text states the current situation only, with no history (CLAUDE.md, "Prompt Surface Consistency").
- Commit by pathspec, in separate `git add` / `git diff --cached` / `git commit` calls (`scripts/commit-sequence-tail.txt`).

## Review Focus

1. **A bundle given by path that is the repository's own template folder** (`box new .codescout/templates/adr k`): the same template, not a clash. Expect it to work as `box new adr k`. Test in Task 4.
2. **A path written another way** (`./recon/`, a trailing slash, a relative path from a subfolder, a symlinked bundle folder): the name is the folder name of the canonical path. Test in Task 4.
3. **A door refusal after the copy** (the key already has a box): every copied file and every folder this make created is removed; a scripts folder that existed before keeps its other files. Test in Task 4.
4. **Two boxes with a verb of the same name** (`adr/tests/test_check.py` and `frictions/tests/test_check.py`): pytest collects both. Test in Task 1.
5. **A link inside a bundle**: a link to a file inside the bundle is read; a link that leaves the bundle is refused by name. Test in Task 3.

---

### Task 1: Verb tests live inside the box

**Files:**
- Move (12): `tests/test_box_{adr_check,adr_heal,albert_feedback_file,bugs_import,bugs_provenance,frictions_admit,frictions_check,frictions_note,frictions_recent,residuals_measure_usage}.py` to `.codescout/scripts/<key>/tests/test_<verb>.py`, with `-` in the verb's stem written as `_` (`residuals/measure-usage.py` gets `residuals/tests/test_measure_usage.py`), and `tests/test_box_root_{measure,repoint}.py` to `.codescout/scripts/tests/test_{measure,repoint}.py`. Use `git mv`.
- Modify: each moved file's verb path (`Path(__file__).resolve().parents[1] / ".codescout" / "scripts" / ...` becomes `Path(__file__).resolve().parent.parent / "<verb>.py"`; a repository-root path becomes `parents[4]` for a box test, `parents[3]` for a root test).
- Modify: `tests/test_box_verbs_have_tests.py` (the scanner), `tests/test_box_verbs_write_only_through_the_door.py:114` (skip `tests/` folders), `scripts/python-tests.py:24-25` (inventory) and `:59` (pytest args), `src/cli/boxes/new.rs:25` (`RESERVED_KEYS` gains `"tests"`) and its test at `new.rs:860`, `.codescout/harness.md` "Add a verb" step 3.
- Stay in `tests/`: `test_box_adr_template.py`, `test_box_albert_feedback_ledger.py`, `test_box_frictions_schema.py`, `test_box_verbs_have_tests.py`, `test_box_verbs_write_only_through_the_door.py` (they test readmes or rules, not one verb).

**Interfaces:**
- Produces: `missing_tests(scripts: Path) -> list[str]` in `tests/test_box_verbs_have_tests.py`, returning paths relative to `scripts` such as `frictions/tests/test_note.py` and `tests/test_repoint.py`. Task 4's bundle check uses the same rule (`<verb>.py` needs `tests/test_<verb>.py`, `-` in the stem written as `_`).

- [ ] **Step 1: Write the failing scanner tests** in `tests/test_box_verbs_have_tests.py`:

```python
def test_the_scanner_wants_the_test_inside_the_box(tmp_path):
    (tmp_path / "box-one").mkdir()
    (tmp_path / "box-one" / "do-it.py").write_text("")
    assert missing_tests(tmp_path) == ["box-one/tests/test_do_it.py"]
    (tmp_path / "box-one" / "tests").mkdir()
    (tmp_path / "box-one" / "tests" / "test_do_it.py").write_text("")
    assert missing_tests(tmp_path) == []

def test_a_root_verb_wants_its_test_in_the_root_tests_folder(tmp_path):
    (tmp_path / "re-point.py").write_text("")
    assert missing_tests(tmp_path) == ["tests/test_re_point.py"]

def test_a_test_file_is_not_a_verb(tmp_path):
    (tmp_path / "k" / "tests").mkdir(parents=True)
    (tmp_path / "k" / "tests" / "test_x.py").write_text("")
    (tmp_path / "tests").mkdir(exist_ok=True)
    (tmp_path / "tests" / "test_y.py").write_text("")
    assert missing_tests(tmp_path) == []
```

Keep `test_every_verb_of_this_repository_has_its_test` as `missing_tests(ROOT / ".codescout" / "scripts") == []`; delete the two old planted-folder tests.

- [ ] **Step 2: Run them to see them fail**
Run: `python3 -m pytest -q tests/test_box_verbs_have_tests.py`
Expected: FAIL (`missing_tests()` takes two arguments).

- [ ] **Step 3: Implement `missing_tests(scripts)`.** A verb is `scripts/<key>/<stem>.py` (box) or `scripts/<stem>.py` (root), never a file under a `tests/` folder; the wanted test is `<owner-dir>/tests/test_<stem with - as _>.py`.

- [ ] **Step 4: Add the door-scanner test** in `tests/test_box_verbs_write_only_through_the_door.py`: `test_a_test_folder_of_a_box_is_not_scanned` plants `k/tests/test_x.py` holding `open("f", "w")` and asserts the scanner at line 114 reports nothing; then make that scanner skip any path with a `tests` folder part below the scripts root.

- [ ] **Step 5: Move the 12 tests with `git mv` and fix each verb path** as in **Files**.

- [ ] **Step 6: Make the runner collect them.** In `scripts/python-tests.py`, the inventory is `tests/test_*.py` plus `.codescout/scripts/**/tests/test_*.py` (relative POSIX paths, sorted together); add `--import-mode=importlib` to the pytest arguments, so two files named `test_check.py` in different boxes both load. Add `test_the_light_lane_collects_a_test_inside_a_box` to `tests/test_python_runner.py`: under `--root tmp_path` with `tests/test_a.py` and `.codescout/scripts/k/tests/test_check.py` and `.codescout/scripts/j/tests/test_check.py` (each `def test_ok(): pass`), the run exits 0 and prints `Selected (3 files):`.

- [ ] **Step 7: Reserve `tests`.** `RESERVED_KEYS` becomes `["batched", "decisions", "flush", "help", "new", "scratch", "tests", "timeline"]`; update the list in `door_input_refuses_what_only_new_can_know`. Step 3 of "Add a verb" in `.codescout/harness.md` reads: "Add its test as `.codescout/scripts/<key>/tests/test_<verb>.py` (a root verb: `.codescout/scripts/tests/test_<verb>.py`). The test loads its verb at `Path(__file__).parent.parent / \"<verb>.py\"` with a fake `codescout` module and reads its key from `Path(__file__).parent.parent.name`." Update the `tests/test_box_<key>_<verb>.py` mention in step 4 the same way.

- [ ] **Step 8: Run the Python lane and the key test**
Run: `python3 ./scripts/python-tests.py --lane light`
Expected: exit 0; `Selected (` count = the old count (12 moved files are still selected, now under `.codescout/scripts/`).
Run: `scripts/with-slot.sh cargo test --no-default-features --lib door_input_refuses_what_only_new_can_know`
Expected: PASS.

- [ ] **Step 9: Commit** (the move, the scanners, the runner, the key and the harness text together: each half alone leaves a red tree).

```bash
git add -A .codescout/scripts tests scripts/python-tests.py src/cli/boxes/new.rs .codescout/harness.md
git diff --cached --name-only
git commit -m "refactor(boxes): a verb's test lives in its box, .codescout/scripts/<key>/tests/test_<verb>.py" -- .codescout/scripts tests scripts/python-tests.py src/cli/boxes/new.rs .codescout/harness.md
```

---

### Task 2: A box records its template version

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs:224-251` (constant, `SCHEMA_KEYS`), `:113` (`CollectionSchema`), `:599` (parse), `:735` (count test).
- Modify: `src/cli/boxes/templates.rs:98` (refuse the key in a template).
- Modify: `src/cli/boxes/open.rs:200-210` (show the line).

**Interfaces:**
- Produces: `pub const KEY_TEMPLATE_VERSION: &str = "template_version";`; `SCHEMA_KEYS: [&str; 17]` with it at index 13, right after `KEY_TEMPLATE`; `CollectionSchema.template_version: Option<u32>`.

- [ ] **Step 1: Write the failing tests**
  - `schema.rs`: rename the count test to `schema_keys_has_seventeen_keys_and_the_write_keys_come_last`, asserting `len() == 17`, `[11] == "commit"`, `[12] == "template"`, `[13] == "template_version"`, `[14] == "candidate_min"`, `[15] == "entry_cap"`, `[16] == "anchored_kinds"`.
  - `schema.rs`: `template_version_is_a_positive_integer`: a readme with `template_version: 2` parses to `Some(2)`; `0`, `-1`, `"two"` each give `SchemaError::Malformed { key: "template_version", .. }`.
  - `templates.rs`: extend `parse_refuses_every_typed_frontmatter_field_by_name` (or a sibling test) so that `template_version: 1` in a template is refused with a reason that contains `template_version`.
  - `open.rs`: `the_open_view_names_the_template_and_its_version`: a box readme with `template: worklog` and `template_version: 3` opens with the line `template: worklog, version 3` right after the header line; with no `template_version`, the line is `template: worklog`; with no `template`, no line.

- [ ] **Step 2: Run them to see them fail**
Run: `scripts/with-slot.sh cargo test --no-default-features --lib -- template_version schema_keys_has the_open_view_names_the_template`
Expected: FAIL (no such constant / no such line).

- [ ] **Step 3: Implement.** Add the constant and the key; parse it beside `parse_template_key`; in `templates::parse`, refuse it with "`template_version` is not allowed in a template: `box new` sets it from `version`"; in the text open view, print the line after the header. The JSON open view carries the same two values under `schema` as `template` and `template_version` when present.

- [ ] **Step 4: Run them to see them pass**
Run: the command of Step 2. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/schema.rs src/cli/boxes/templates.rs src/cli/boxes/open.rs
git diff --cached --name-only
git commit -m "feat(boxes): a box readme records template_version, and the open view shows the template and its version" -- src/librarian/lifecycle/schema.rs src/cli/boxes/templates.rs src/cli/boxes/open.rs
```

---

### Task 3: A template is a folder bundle

**Files:**
- Move: `src/cli/boxes/templates/{issues,runtime,worklog}.md` to `src/cli/boxes/templates/<name>/readme.md`, each with `version: 1` added to its frontmatter; `.codescout/templates/adr.md` to `.codescout/templates/adr/readme.md` with `version: 1`.
- Modify: `src/cli/boxes/templates.rs` (`Template`, `parse`, `builtin`, `load`, `repo_files`, the module doc, the tests), `src/cli/boxes/new.rs:403-410` (the broken-file lookup), `src/prompts/mod.rs:2812` (the include path), `tests/test_box_adr_template.py:6`, the template-planting tests at `src/cli/boxes/mod.rs:2305-2360` and `src/cli/boxes/open.rs:2075-2090` (plant folders), the comments in `.codescout/key-space.toml:49-57`, the doc comments at `src/cli/boxes/mod.rs:36` and `src/main.rs:254`, `NEW_USAGE` line "A template is built in, or a file .codescout/templates/<name>.md of the repository." and `.codescout/harness.md` "Making a box".

**Interfaces:**
- Consumes: Task 2's refusal of `template_version` in a template.
- Produces, in `src/cli/boxes/templates.rs`:
  - `pub struct BundleFile { pub rel: String, pub bytes: Vec<u8> }` — `rel` is `"<verb>.py"` or `"tests/test_<verb>.py"`.
  - `Template` gains `pub version: u32`, `pub version_defaulted: bool`, `pub files: Vec<BundleFile>`, `pub left_out: Vec<String>` (bundle-relative paths of files `read_bundle` did not take, other than `__pycache__` and dotfiles).
  - `pub fn read_bundle(dir: &Path, name: &str, origin: Origin) -> Result<Template, String>` — reads `dir/readme.md` and the bundle files through `ReadDoor::new(vec![dir.to_path_buf()])`.
  - `pub fn verbs(t: &Template) -> Vec<&str>` — the verb stems of `t.files`, sorted.
  - `Loaded.broken` names a folder as `"<name>/"` and a stray file as `"<name>.md"`.

- [ ] **Step 1: Write the failing tests** in `templates.rs` `mod tests` (folders planted in a `tempfile::tempdir()`):
  - `the_builtin_set_is_issues_runtime_and_worklog_each_at_version_1`: names `["issues", "runtime", "worklog"]`, each `version == 1`, `!version_defaulted`, `files.is_empty()`.
  - `load_reads_a_repository_bundle_with_its_verbs_and_tests`: `.codescout/templates/notes/{readme.md, add-one.py, tests/test_add_one.py}` loads `notes` with `Origin::Repo` and `files` rels `["add-one.py", "tests/test_add_one.py"]`.
  - `a_template_file_in_the_folder_is_broken_with_the_move_remedy`: `.codescout/templates/notes.md` gives `broken == [("notes.md", r)]` with `r` containing `notes/readme.md`.
  - `read_bundle_refuses_a_verb_without_its_test` (reason names `tests/test_x.py`), `read_bundle_refuses_a_test_without_its_verb`, `read_bundle_refuses_a_verb_with_a_core_name_and_keeps_check` (`find.py` refused; `check.py` with its test accepted).
  - `read_bundle_skips_pycache_and_dotfiles`: `__pycache__/x.pyc` and `.hidden.py` are not in `files`.
  - `#[cfg(unix)] read_bundle_reads_a_link_inside_the_bundle_and_refuses_one_that_leaves_it` (Review Focus 5).
  - `a_template_without_version_is_version_1_and_says_so`: `version == 1`, `version_defaulted == true`; `version: 0` and `version: x` are refused with a reason containing `version`.
  - Rewrite `load_merges_the_repository_templates_and_keeps_going_past_a_broken_one`, `a_broken_repository_file_removes_the_builtin_of_its_name` and the link tests to plant folders.

- [ ] **Step 2: Run them to see them fail**
Run: `scripts/with-slot.sh cargo test --no-default-features --lib boxes::templates`
Expected: FAIL (no `read_bundle`, no `version`).

- [ ] **Step 3: Implement.** `parse` takes `version` out of `extra` like `lifetime` (a positive integer; absent gives 1 with `version_defaulted`). `builtin` embeds `templates/<name>/readme.md` with `include_str!` (no new dependency). `load` lists the folders directly in `.codescout/templates/` that hold `readme.md` and reads each with `read_bundle`; a `*.md` file there is broken with "a template is a folder: move it to `<name>/readme.md`". `read_bundle` copies only `*.py` directly in the bundle and `tests/test_*.py`, and puts any other file in `left_out` (not a refusal; Task 4 prints it).

- [ ] **Step 4: Move the files and fix the callers** listed in **Files**; the existing `box new adr`, `box new issues bugs` and `box new worklog s` tests in `tests/cli_box.rs:1668-1800` must pass unchanged.

- [ ] **Step 5: Run the tests**
Run: `scripts/with-slot.sh cargo test --no-default-features --lib boxes::`
Run: `scripts/with-slot.sh cargo test --no-default-features --test cli_box box_new`
Run: `scripts/with-slot.sh cargo test --no-default-features --lib prompts::`
Run: `python3 -m pytest -q tests/test_box_adr_template.py`
Expected: all PASS.

- [ ] **Step 6: Commit**

```bash
git add -A src/cli/boxes .codescout/templates src/prompts/mod.rs src/main.rs tests/test_box_adr_template.py .codescout/key-space.toml .codescout/harness.md
git diff --cached --name-only
git commit -m "refactor(boxes): a template is a folder bundle with a version; the built-ins and adr become folders" -- src/cli/boxes .codescout/templates src/prompts/mod.rs src/main.rs tests/test_box_adr_template.py .codescout/key-space.toml .codescout/harness.md
```

---

### Task 4: `box new` takes a path and copies the bundle

**Files:**
- Modify: `src/cli/boxes/templates.rs` (`Origin::Path`), `src/cli/boxes/new.rs` (`make`, `door_input`, `NEW_USAGE`), `.codescout/harness.md` "Making a box".
- Test: `tests/cli_box.rs` (after the `box new` block at `:1668`), `src/cli/boxes/new.rs` `mod tests`.

**Interfaces:**
- Consumes: `templates::read_bundle`, `templates::verbs`, `Template.{version, version_defaulted, files}` (Task 3); `KEY_TEMPLATE_VERSION` (Task 2).
- Produces: `fn is_path(arg: &str) -> bool` (contains `/` or starts with `.`); `fn copy_bundle(root: &Path, key: &str, t: &Template) -> Result<Copied, String>` and `struct Copied { files: Vec<PathBuf>, dirs: Vec<PathBuf> }` with `fn undo(self)` that removes the files, then the folders it created, deepest first, and only when empty.

- [ ] **Step 1: Write the failing tests**
  - `new.rs`: `door_input_writes_the_template_version`: `v["extra"]["template_version"] == 1` for `worklog`.
  - `new.rs`: `is_path_tells_a_path_from_a_name`: `"recon"` false; `"./recon"`, `"../x/recon"`, `"/abs/recon"`, `"t/recon/"` true.
  - `cli_box.rs`, each in a fresh fixture repository with a bundle `recon/{readme.md, note.py, tests/test_note.py}` outside it (a temp dir):
    - `box_new_from_a_path_copies_the_verbs_and_tests_and_records_the_version`: exit 0; `.codescout/scripts/recon/note.py` and `.codescout/scripts/recon/tests/test_note.py` hold the bundle's bytes; the readme frontmatter has `template: recon` and `template_version: 1`; stdout names `note` and holds one `git add` line naming the readme, both copied files, and nothing else.
    - `box_new_from_a_path_written_another_way_is_the_same_bundle` (Review Focus 2): `<dir>/recon/` with a trailing slash, and a symlink to the bundle folder, both make the template `recon`.
    - `box_new_from_a_path_refuses_a_name_clash`: a bundle folder named `worklog` is refused (exit 2) with `rename the bundle folder`, and nothing is written.
    - `box_new_by_path_to_the_repositorys_own_template_is_not_a_clash` (Review Focus 1): `box new .codescout/templates/adr k` exits 0, like `box new adr k`.
    - `box_new_refuses_before_writing_when_a_script_of_the_key_exists`: plant `.codescout/scripts/recon/note.py`; exit 2, the reason names that file, no readme is written, the planted file is unchanged.
    - `a_door_refusal_after_the_copy_leaves_nothing_behind` (Review Focus 3). The door refuses a collection folder that already holds files ("the folder {dir} already holds files", `src/librarian/tools/create_lifecycle.rs:472`), and the pre-checks do not look at the box folder, so this refusal comes after the copy. The test: make the `recon` box first with `box new worklog recon`, commit it, plant `.codescout/scripts/recon/keep.py` and its test; then `box new <bundle> recon` exits 2, `note.py` and `tests/test_note.py` are gone, `keep.py` and its test are still there.
    - `box_new_says_when_a_bundle_has_no_version`: a bundle without `version` makes the box with `template_version: 1`, and stdout holds one line that says the version was taken as 1.

- [ ] **Step 2: Run them to see them fail**
Run: `scripts/with-slot.sh cargo test --no-default-features --test cli_box box_new_`
Run: `scripts/with-slot.sh cargo test --no-default-features --lib boxes::new`
Expected: the new tests FAIL; the old `box_new` tests PASS.

- [ ] **Step 3: Implement `make` in this order** (spec, "`box new`"): resolve the template (a path: `read_bundle` of its canonical path, name = its folder name, `Origin::Path`; a name: `load` as today); refuse a clash when a loaded template has the same name and its folder is not the same canonical path (built-ins always clash); check every destination under `.codescout/scripts/<key>/` before any write; `copy_bundle`; the door create, with `template_version` in `extra` (`door_input`); on a door error, `Copied::undo` and return the door's error; answer with the copied verbs, the version note when `version_defaulted`, the note of files left out, and one commit line naming every written path. A JSON answer adds `"verbs": [...]` and `"files": [...]`.

- [ ] **Step 4: Update the texts.** `NEW_USAGE`: "codescout box new <template> <key> --title \"<title>\"    make a box from a template: a name, or the path of a template folder" and "A template is built in, or a folder .codescout/templates/<name>/ of the repository, or any folder given by path; box new copies its verbs and their tests into .codescout/scripts/<key>/." `.codescout/harness.md` "Making a box": the bundle layout, the path form, the copy, `template_version`, and that a migration of a box is the template author's script run with `codescout py`.

- [ ] **Step 5: Run the tests**
Run: the commands of Step 2. Expected: all PASS.

- [ ] **Step 6: Commit**

```bash
git add src/cli/boxes/templates.rs src/cli/boxes/new.rs tests/cli_box.rs .codescout/harness.md
git diff --cached --name-only
git commit -m "feat(boxes): box new takes a template folder by path, copies its verbs and tests, and undoes the copy when the door refuses" -- src/cli/boxes/templates.rs src/cli/boxes/new.rs tests/cli_box.rs .codescout/harness.md
```

---

### Integration

- [ ] Run `./scripts/gate.sh` on the integrated branch. Expected: green. Then merge as `docs/RELEASE.md` says.
- [ ] Part 2 (`claude-plugins`: the recon bundle and its migration) gets its own plan from the spec's section "The inbox shape".
