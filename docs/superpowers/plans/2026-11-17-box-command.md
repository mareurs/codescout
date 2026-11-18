# Box command Implementation Plan (plan 2 of 2)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One CLI command, `codescout box`, opens a box (its index, hot view and verbs), runs a verb script through `codescout py`, checks a box, and commits the new entries a verb created when the box's readme allows it; `albert-feedback` gets the first verb, `file`.

**Architecture:** Part A (Tasks 1-2) is pure Rust in the lifecycle layer and needs no runner: the readme key `commit` and the log-disagreement check. Part B (Tasks 3-7) is a thin dispatcher in `src/cli/boxes/` that spawns `codescout py`, plus the `file` verb, the root index and the `CLAUDE.md` section. Part B starts only after the runner branch `feat/script-runner-20261117` is merged into `experiments`.

**Tech Stack:** Rust (clap, serde_json, git through `std::process::Command`), Python 3 standard library for the verb, pytest for the verb's tests.

**Spec:** `docs/superpowers/specs/2026-11-17-box-pattern-design.md` (id `c0073a29db1053a4`). Where its § Amendments differ from an older section, the amendment is the design. Runner spec: `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (id `b2b59212e0646e0b`).

## Global Constraints

- Verbs live at `.codescout/scripts/<box-key>/<verb>.py`. State lives at `.codescout/state/<box-key>/`, below a folder whose `.gitignore` holds `*`, written with the pattern of `write_self_ignore` (`src/sqlite_vec_ext.rs`).
- A verb runs ONLY through `codescout py <file> [args]`. Exit 70 is the runner's failure code, exit 2 is a usage error, any other code is the script's.
- `<box-key>` and `<verb>` are plain names: they are validated before a path is built (no `/`, no `\`, no `..`, not empty, no leading `.`). A key also passes the collection key rules that `load_collection` applies.
- `--project <dir>` and `--json` behave as on `codescout hot-view` (`src/cli/hot_view.rs`).
- Exit codes: 0 means shown; 2 with a `NOT SHOWN — <reason>` line means not shown; a verb's own exit code passes through; a dispatcher refusal prints `NOT DONE — <reason>` and exits 2.
- The index does not list entries and does not list verbs. A verb's name is its file stem; its description is the first line of its module docstring, read as text (the binary does not start Python to read it).
- `check` is a reserved verb name. A file `check.py` is the box's own check, run after the lifecycle findings.
- No command of this plan pushes. No command passes `--no-verify`.
- The gate stays offline.
- `CLAUDE.md` stays within `CLAUDE_MD_BYTE_BUDGET` (6,000 bytes, raised from 5,900 on 2026-11-18 for the "Boxes" section; the file is 5,969 bytes after Task 8).
- `SCHEMA_KEYS` becomes 12 keys. `TABLE_COLUMNS` and the eight pinned check names do not change.

## Review Focus

1. **A box key or verb that tries to leave its folder** (`../x`, `a/b`, `.hidden`, an absolute path): the dispatcher refuses it before it builds any path. Pinned in Task 3.
2. **A commit while another session has a staged path and a third path is dirty:** only the verb's new files enter the commit; afterwards the other staged path is still staged and the dirty path is still dirty. Pinned in Task 5.
3. **A file the verb "created" that existed before, or that is in `HEAD`:** the dispatcher does not commit at all and prints the files. Pinned in Task 5.
4. **A failing pre-commit hook:** the new files stay in the working tree, the hook's output is shown, the exit is non-zero, and the shared index is unchanged. Pinned in Task 5.
5. **Opening a box on a machine with no Python environment:** it works and creates no environment. Pinned in Task 3.

## Preconditions and rulings

- Settled by peers on 2026-11-17 (answers by socket): no other session builds any part of this plan, and no operator decision changes it (`codescout-47`, `codescout-ff`, the lifecycle session `31731474`).
- `parse_schema` reads only its named keys, so a hand-written `commit:` is ignored today; `collection_readme` refuses any key outside `SCHEMA_KEYS` (verified in `src/librarian/lifecycle/schema.rs` and `collection.rs`).
- The runner is merged into `experiments` (`f5f6dc19b`) and re-scouted on that tree. It keeps its environment outside the checkout (`<state dir>/codescout/venvs/<hash>/`, `src/cli/py/mod.rs`). It sets `CODESCOUT_BIN`, `CODESCOUT_PROJECT` and `PYTHONPATH` (the helper directory first) for the script (`run_script`, `src/cli/py/run.rs`). `--project <dir>` goes before the script path. Exit 70 is a runner failure and exit 2 a usage problem; a script's own exit code passes through.
- Ruling P-6 (scout, 2026-11-18): the runner starts the script's interpreter with `-P` (Python 3.11 and later) and never sets `PYTHONSAFEPATH`, because every child would inherit it and the repository hooks (`python3 scripts/publish-identity.py`) would fail to import their sibling modules. `codescout box` must not export `PYTHONSAFEPATH`, a changed `PYTHONPATH` or any other interpreter variable to a verb or to `git`. Task 5 starts `git` with `GIT_INDEX_FILE` and nothing else added.
- Ruling P-7 (scout, 2026-11-18): a test that spawns `codescout py` takes the runner's own offline recipe (`tests/cli_py.rs`): `CODESCOUT_PY_INSTALLER=pip`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` set to scratch directories, all through `Command::env`, never on the test process. No test installs a package from the network.
- Ruling P-8 (scout, 2026-11-18): the helper module has `call(tool, **args)` and a `_Doc` class with one method per `doc` action, each `def <action>(self, **args)`. A step-lock test (`src/cli/py/mod.rs`) keeps that list equal to `doc`'s advertised actions. Task 4 changes only `_Doc.create`, and adds no other `def <name>(self, **args):` method to `_Doc`.
- Ruling P-9 (pre-flight, 2026-11-18): inside a `--lib` test `self_exe()` is the test binary, not `codescout`, so a unit test that spawns `self_exe() py ...` would start the test harness. Therefore `run_verb` and the `py status` line take the binary as a parameter (`exe: &Path`; production passes `self_exe()?`). Every test that runs Python or the real `codescout` binary (Task 3 `opening_the_root_creates_no_python_environment`, Task 4 `the_verb_exit_code_passes_through`, `arguments_and_stdin_reach_the_verb`, `the_verb_sees_its_box`, `state_written_by_a_verb_leaves_git_status_clean`, `doc_create_records_the_created_file`, `the_log_holds_through_the_door`, Task 6 `check_py_runs_after_the_findings`) is an integration test in `tests/cli_box.rs`, built on `env!("CARGO_BIN_EXE_codescout")` with the fixture shape of `tests/cli_py.rs` and `tests/cli_call.rs` (P-7 environment). Run it with `scripts/with-slot.sh cargo test --no-default-features --test cli_box`. Tests of pure logic (names, docstring line, verb discovery, `NOT SHOWN` and `NOT DONE` lines, Task 5 git tests, Task 6 findings) stay `--lib`.
- Ruling P-10 (pre-flight): Task 4's `check_is_reserved` test reads: `codescout box <key> check`, with a `check.py` present and no Task 6 yet, prints `NOT DONE — check is reserved: it is run by codescout box <key> check` and exits 2, and never runs `check.py` as an ordinary verb. `run_verb` itself accepts any verb stem, including `check`, because Task 6 calls it for `check.py`; the reservation is in the dispatcher (`mod.rs`). Task 6 replaces that arm and its test.
- Ruling P-11 (pre-flight): Task 5's "call it after exit 0" is `pub fn run_and_commit(exe, root, key, verb, args) -> Result<i32>` in `run_verb.rs`: it loads the collection schema, calls `run_verb`, and on code 0 calls `commit_new_entries`. The dispatcher in `mod.rs` calls `run_and_commit` from Task 5 on; before that it calls `run_verb`.
- Ruling P-12 (pre-flight): the Python tests of the helper module are in `tests/test_py_helper_module.py`. Task 4 adds its `box` object tests and the `CODESCOUT_BOX_CREATED` append test there (light lane), and keeps that file green.
- Ruling P-1: the module is `src/cli/boxes/`, because `box` is a Rust keyword; the subcommand is still named `box`.
- Ruling P-2: the switch is stored as `CollectionSchema.commit_new_entries: bool`. The only accepted readme value is the string `new-entries`; absent means `false`. A one-variant enum would add a type and decide nothing.
- Ruling P-3: the machine-local veto is the git config value `codescout.boxCommit`. The value `false` forbids every verb commit in that checkout. It lives in `.git/config`, so it is never committed.
- Ruling P-4: the created-files channel is the environment variable `CODESCOUT_BOX_CREATED`, the path of a temporary file outside the repository. The helper module's `doc.create` appends the repository-relative path of each file it created, one per line. The dispatcher commits only the paths in that file that ALSO pass the conditions of spec § 6, so a path written by another session into the same folder is never committed.
- Ruling P-5: the citation of a `known` entry stays in the body (`**Known?** yes, docs/issues/...`), as the readme says today. `codescout-47` proposed a field; adding one changes the schema of a live ledger and is the operator's decision, not this plan's.

---

## Part A — no runner needed

### Task 1: The `commit` readme key

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`KEY_COMMIT`, `SCHEMA_KEYS`, `CollectionSchema`, `parse_schema`, a `parse_commit` helper beside `parse_hot_cap`)
- Modify: every literal of `CollectionSchema` (today in `schema.rs`, `entry.rs`, `collection.rs`, `hot_view.rs`, `write/tests.rs`, `tracker_migration/plan/tests.rs`)
- Test: the `schema.rs` test module; `src/librarian/lifecycle/collection.rs` tests for `collection_readme`

**Interfaces:**
- Produces: `pub const KEY_COMMIT: &str = "commit";`, `pub const SCHEMA_KEYS: [&str; 12]` with `KEY_COMMIT` last, `pub commit_new_entries: bool` on `CollectionSchema`.

- [ ] **Step 1: Write the failing tests** in the `schema.rs` test module:
  - `commit_is_absent_by_default`: a readme without `commit` parses with `commit_new_entries == false`.
  - `commit_new_entries_is_read`: `commit: new-entries` parses with `commit_new_entries == true`.
  - `commit_takes_only_new_entries`: each of `commit: true`, `commit: yes`, `commit: all`, `commit: 5` is `Err` and contains `SchemaError::Malformed { key: "commit", .. }` whose detail names `new-entries`.
  - `schema_keys_has_twelve_keys_and_commit_is_last`: `SCHEMA_KEYS.len() == 12` and `SCHEMA_KEYS[11] == "commit"`.
  And in the `collection.rs` tests: `a_collection_readme_can_carry_commit`: `collection_readme(Lifecycle::Ledger, "T", extra_with("commit", "new-entries"), "")` is `Ok`, and its text parsed back has `commit_new_entries == true`.

- [ ] **Step 2: Run them and see them fail.**
  Run: `scripts/with-slot.sh cargo test --no-default-features --lib lifecycle::schema lifecycle::collection`
  Expected: compile error (no `commit_new_entries`), then the five tests fail.

- [ ] **Step 3: Implement.** Add the constant, the field, `parse_commit(fm, &mut errs) -> bool` (absent → `false`; the JSON string `"new-entries"` → `true`; anything else → `malformed(KEY_COMMIT, "must be `new-entries`, or absent")` and `false`). Add `commit_new_entries: false` to every literal that the compiler names.

- [ ] **Step 4: Run the tests and see them pass**, then the whole lifecycle module: `scripts/with-slot.sh cargo test --no-default-features --lib lifecycle`. Expected: PASS, no warnings.

- [ ] **Step 5: Commit** by pathspec: `feat(lifecycle): the readme key commit: new-entries (SCHEMA_KEYS has 12 keys)`.

### Task 2: An entry whose log disagrees with its status

**Files:**
- Modify: `src/librarian/lifecycle/log.rs` (add one pure function)
- Test: the `log.rs` test module

**Interfaces:**
- Consumes: `LogItem`, `status_after` (exist in `log.rs`), `EntryMeta.log` and `EntryMeta.status` (`entry.rs`).
- Produces: `pub fn log_disagreement(status: &str, log: &[LogItem]) -> Option<String>`: `None` when `log` is empty or the status after the last item equals `status`; otherwise `Some(<one line>)` that names both statuses, for example `the log ends at "open" but the status is "fixed"`. Task 6 prints it.

- [ ] **Step 1: Write the failing tests:** `an_empty_log_never_disagrees`; `a_log_that_ends_at_the_status_agrees` (created `open`, then `open -> known`, status `known`); `a_hand_edited_status_disagrees` (same log, status `fixed`; the line contains `"known"` and `"fixed"`); `a_confirmation_counts_as_the_last_status` (… `known confirmed`, status `known` → `None`).
- [ ] **Step 2: Run them:** `scripts/with-slot.sh cargo test --no-default-features --lib lifecycle::log`. Expected: FAIL (no function).
- [ ] **Step 3: Implement** with `status_after` on the last item.
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Commit:** `feat(lifecycle): log_disagreement names an entry whose status disagrees with its log`.

---

## Part B — starts after the runner is merged into `experiments`

Before Task 3, the controller re-scouts, on the merged tree: `src/cli/py/{mod,run}.rs` (the `codescout py` argument shape and exit codes), `src/cli/py/codescout.py` (`call`, `_Doc.create`), `src/util/self_exe.rs` (`self_exe()`), and how the runner's own tests run a script offline. Any difference from this plan is a ruling in the ledger before dispatch. Done 2026-11-18 on `f5f6dc19b`: the differences are rulings P-6 to P-8 above.

### Task 3: `codescout box` opens a box

**Files:**
- Create: `src/cli/boxes/mod.rs` (`BoxArgs`, `run`), `src/cli/boxes/open.rs` (root and collection views), `src/cli/boxes/names.rs` (plain-name validation, verb discovery, docstring line)
- Modify: `src/cli/mod.rs` (module), `src/main.rs` (`Commands::Box`, `#[command(name = "box")]`, beside `HotView`)
- Test: unit tests in each new file, with the `Repo` fixture shape of `src/cli/hot_view.rs` tests

**Interfaces:**
- Consumes: `load_collection`, `hot_view`, `render_markdown` (as `src/cli/hot_view.rs::show` uses them); `lookup_git_root`.
- Produces: `pub struct BoxArgs { key: Option<String>, verb: Option<String>, args: Vec<String> (trailing, hyphen values allowed), project: Option<PathBuf>, json: bool }`; `pub fn plain_name(s: &str) -> Result<&str, String>`; `pub fn verbs(root: &Path, box_key: Option<&str>) -> Vec<Verb>` with `Verb { name: String, description: String, path: PathBuf }`; `pub const ROOT_INDEX: &str = ".codescout/harness.md";`.

What it prints:
- `codescout box`: the body of `.codescout/harness.md` (or one line saying it is missing), then the state lines of spec § 5 (repository name, branch, head, dirty-path count; binary version and the line of `codescout py status`; OS; each collection with its lifecycle and hot count; root verbs; the count of `.md` topics under `.codescout/memories/`, with the call that lists them, `memory(action="list")`), then one line per folder under `.codescout/scripts/` or `.codescout/state/` whose box does not exist.
- `codescout box <key>`: the readme body (frontmatter removed), the hot view as `codescout hot-view` prints it, then `verbs:` and one line per verb, `- <name>: <description>`, or `verbs: none`.

- [ ] **Step 1: Write the failing tests:**
  - `plain_name_refuses_paths`: `""`, `".."`, `"a/b"`, `"a\\b"`, `".x"`, `"/abs"` are refused; `"albert-feedback"`, `"file"` pass.
  - `opening_a_box_lists_a_verb_and_forgets_it_when_deleted`: write `.codescout/scripts/l/file.py` with docstring `"""File one finding.\n\nMore."""`; the output has `- file: File one finding.`; delete the file; the output has `verbs: none`; the readme was not edited.
  - `a_verb_without_a_docstring_has_an_empty_description`.
  - `an_unknown_box_exits_2_not_shown` and `a_key_with_a_slash_exits_2_not_shown` (one line each).
  - `a_collection_with_verbs_has_no_collection_invalid_finding`: verbs under `.codescout/scripts/l/` and the hot view of `l` prints no `problems found` line.
  - `the_root_names_a_script_folder_whose_box_is_gone`: `.codescout/scripts/gone/x.py` with no collection `gone` → a line naming `gone`.
  - `opening_the_root_creates_no_python_environment`: run with `XDG_STATE_HOME` set to an empty temp dir; after the call that dir holds no `codescout/venvs` entry, and the exit is 0.
  - `json_shapes`: `--json` on the root and on a key each emit one object with `"shown": true`; a failure emits `{"shown": false, "not_shown": ...}`.
- [ ] **Step 2: Run them:** `scripts/with-slot.sh cargo test --no-default-features --lib cli::boxes`. Expected: FAIL (no module).
- [ ] **Step 3: Implement.** The docstring line: the first non-empty line after an opening `"""` or `'''` that is the first statement of the file (skip a shebang, an encoding comment, any other `#` comment line and blank lines, as Python does: a comment is not a statement), trimmed, closing quotes removed. The `py status` line comes from spawning `self_exe() py --project <root> status`; on any spawn failure print `python environment: unknown (<reason>)` and keep exit 0.
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Commit:** `feat(cli): codescout box opens the root box and a collection box`.

### Task 4: `codescout box <key> <verb>` runs a verb

**Files:**
- Create: `src/cli/boxes/run_verb.rs`
- Modify: `src/cli/py/codescout.py` (a `box` object: `box.key()`, `box.dir()`, `box.state_dir()`; `_Doc.create` appends to `CODESCOUT_BOX_CREATED` when it is set), `src/cli/boxes/mod.rs`
- Test: unit tests in `run_verb.rs`; the runner's step-lock test in `src/cli/py/mod.rs` must stay green unchanged

**Interfaces:**
- Consumes: `plain_name`, `verbs` (Task 3); `self_exe()`.
- Produces: `pub struct VerbRun { code: i32, created: Vec<String> /* repo-relative, as the helper wrote them */, before: BTreeSet<String> /* files in the box folder before the run */ }`; `pub fn run_verb(root, key, verb, args) -> Result<VerbRun>`. Task 5 consumes `VerbRun`.

Environment given to the verb, besides what `codescout py` sets: `CODESCOUT_BOX_KEY`, `CODESCOUT_BOX_DIR` (repo-relative collection folder), `CODESCOUT_BOX_STATE` (absolute `.codescout/state/<key>/`, created with its self-ignoring `.gitignore` before the verb starts), `CODESCOUT_BOX_CREATED`. Stdin is inherited; stdout and stderr pass through.

- [ ] **Step 1: Write the failing tests:**
  - `a_missing_verb_is_not_done`: exit 2, `NOT DONE — ` line naming the verb and listing the verbs that exist.
  - `check_is_reserved`: `run_verb(.., "check", ..)` is routed to Task 6's check, never to `check.py` directly.
  - `the_verb_exit_code_passes_through`: a verb that does `raise SystemExit(7)` gives 7.
  - `arguments_and_stdin_reach_the_verb`: a verb that prints `sys.argv[1:]` and `sys.stdin.read()`.
  - `the_verb_sees_its_box`: a verb that prints the three `CODESCOUT_BOX_*` values; `box.key()` returns the key.
  - `state_written_by_a_verb_leaves_git_status_clean`: a verb writes `CODESCOUT_BOX_STATE/cursor`; `git status --porcelain` prints nothing.
  - `doc_create_records_the_created_file`: a verb that calls `codescout.doc.create(collection=<key>, ...)` leaves one repo-relative path in `VerbRun.created`.
  - `the_log_holds_through_the_door`: a verb creates an entry and changes its status twice with `codescout.doc.update`; the entry's frontmatter `log` has three items (one `created`, two with ` -> `). This is the test that plan 1 moved here (spec § Amendments).
  A test that needs Python reuses the runner's offline fixture (scouted before this task); it never downloads.
- [ ] **Step 2: Run them:** `scripts/with-slot.sh cargo test --no-default-features --lib cli::boxes::run_verb`. Expected: FAIL.
- [ ] **Step 3: Implement.** Spawn `self_exe() py --project <root> <verb path> <args>`; never call Python directly.
- [ ] **Step 4: Run them**, plus `cli::py`. Expected: PASS.
- [ ] **Step 5: Commit:** `feat(cli): codescout box runs a verb through codescout py`.

### Task 5: Commit the new entries of a run

**Files:**
- Create: `src/cli/boxes/commit.rs`
- Modify: `src/cli/boxes/run_verb.rs` (call it after exit 0)
- Test: unit tests in `commit.rs`, each in a temporary git repository with a real `git`

**Interfaces:**
- Consumes: `VerbRun` (Task 4), `CollectionSchema.commit_new_entries` (Task 1).
- Produces: `pub enum CommitOutcome { Committed { sha: String, paths: Vec<String> }, NotCommitted { reason: String, paths: Vec<String> } }`; `pub fn commit_new_entries(root, schema, key, verb, run: &VerbRun) -> Result<CommitOutcome>`.

The conditions are spec § 6, items 1-5, verbatim in effect: the readme says `commit: new-entries`; `git config codescout.boxCommit` is not `false`; every path in `run.created` is inside the box folder, was not in `run.before`, is not in `HEAD` (`git cat-file -e HEAD:<path>` fails), and exists; the list is not empty. When one fails: no commit, print `not committed: <reason>` and the paths. When all hold: a private index in a temporary file (`GIT_INDEX_FILE`): `git read-tree HEAD`, `git update-index --add -- <paths>`, `git commit -m <message>` with that index (hooks run; no `--no-verify`); then, on success only, `git update-index --add -- <paths>` in the shared index. Stage exact file names only, never a folder (the hooks refuse a blanket add). Message: `docs(trackers): <key>: <verb> filed <n> entr(y|ies)` and one line per key below it.

- [ ] **Step 1: Write the failing tests:**
  - `it_commits_one_new_entry_and_nothing_else`: a peer path staged in the shared index and a third tracked path dirty; after the commit `git show --name-only HEAD` lists only the entry; `git diff --cached --name-only` still lists the peer path; `git diff --name-only` still lists the dirty path; `git status --porcelain -- <entry>` prints nothing.
  - `it_does_not_commit_without_the_key`, `it_does_not_commit_under_the_veto` (`git config codescout.boxCommit false`), `it_does_not_commit_a_file_that_existed_before`, `it_does_not_commit_a_path_already_in_head`, `it_does_not_commit_a_path_outside_the_box` — each: `NotCommitted`, `HEAD` unchanged, shared index unchanged.
  - `a_failing_hook_leaves_the_files_and_the_index`: a `pre-commit` hook that exits 1 and prints `nope`; the outcome carries `nope`; the entry file exists untracked; `HEAD` and the shared index are unchanged; the command exits non-zero.
  - `nothing_in_this_module_pushes`: the source text of `src/cli/boxes/` contains no `"push"` literal.
- [ ] **Step 2: Run them:** `scripts/with-slot.sh cargo test --no-default-features --lib cli::boxes::commit`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Commit:** `feat(cli): codescout box commits the new entries of a verb run, by a private index`.

### Task 6: `codescout box <key> check`

**Files:**
- Create: `src/cli/boxes/check.rs`
- Test: unit tests in `check.rs`

**Interfaces:**
- Consumes: `load_collection` (its `tree.problems`), `log_disagreement` (Task 2), `run_verb` for `check.py` (Task 4).
- Produces: the text report, and one `--json` object `{"shown": true, "scope", "problems": [...], "log_disagreements": [...], "box_check": {"code", "ran"}}`.

The first line names the scope: `check: <key> (<dir>). Scope: this collection folder only; a cited target in another folder is not checked.` Exit 0 when nothing is found and `check.py` (if any) exits 0; exit 1 when findings exist; the `check.py` code passes through when it is not 0.

- [ ] **Step 1: Write the failing tests:** `a_clean_box_checks_clean`; `a_hand_edited_status_is_reported` (entry with log ending `open`, status `fixed`); `a_broken_entry_is_reported`; `check_py_runs_after_the_findings` (its output follows them); `the_scope_line_comes_first`.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Commit:** `feat(cli): codescout box <key> check reports a box's findings and runs its check.py`.

### Task 7: The `file` verb for `albert-feedback`

**Files:**
- Create: `.codescout/scripts/albert-feedback/file.py`
- Create: `tests/test_box_albert_feedback_file.py` (light lane; it loads the verb with `importlib` and replaces `codescout` with a fake module in `sys.modules`)
- Create: `tests/test_box_verbs_write_only_through_the_door.py` (light lane; scans every `.codescout/scripts/**/*.py`)
- Modify: `docs/trackers/ledgers/albert-feedback/readme.md` (`commit: new-entries`; the duplicate-search and scrub rules shrink to one line each that names the verb). This file is edited through `doc(update)` on the readme, never with `edit_file`.

**Interfaces:**
- Consumes: the helper module (`codescout.doc.find_iter`, `codescout.doc.create`, `codescout.box`), the ledger schema (kinds `bug, friction, doc-drift, perf, win, note`; fields `severity` enum `low|med|high`, `surface`, `build`; statuses `open`, `known`, `fixed`, `wontfix`).
- Produces: the verb contract. Input on stdin: one JSON object `{"entry_kind", "title", "status"?, "fields": {"severity", "surface", "build"}, "body"}`. Output: the new key on the first line, then `candidates:` and at most three lines `- <path or key>: <title>`, or `candidates: none`.

Rules, from the spec § 10 and from `codescout-47`, who filed 19 entries by hand:
- Replace the checkout root (`CODESCOUT_PROJECT`) with `<project>` in the title, the fields and the body; then refuse (`NOT DONE — `, exit 2) when any other absolute path remains (`/home/`, `/Users/`, `/tmp/`, a Windows drive path), naming each string.
- Refuse when a live entry of the box has the same normalised title (lowercase, whitespace collapsed, punctuation removed), naming that entry.
- `status` is optional and passed through unchanged; the verb never chooses `known` or `fixed` by itself. It never sends a `closed` field (the server sets it for a terminal status).
- Search the open bugs (`docs/issues/`, statuses open, taken, investigating) and the frictions (`docs/trackers/frictions/`) by title words, with `doc.find_iter` and no semantic filter; return at most three candidates, best first. It still files the entry.
- Create through `codescout.doc.create(collection="albert-feedback", ...)` and print the key. It never rewrites an existing entry.

- [ ] **Step 1: Write the failing tests** (pytest, with the fake `codescout`):
  - `test_the_root_is_replaced`; `test_another_absolute_path_is_refused_and_named`; `test_an_equal_title_is_refused`; `test_candidates_are_capped_at_three`; `test_the_status_is_passed_through_and_never_chosen`; `test_no_closed_field_is_sent`; `test_the_first_output_line_is_the_key`.
  - In the second file: `test_no_verb_opens_a_file_for_writing`: no verb source contains `open(` with a `w`, `a`, `x` or `+` mode, `.write_text(`, `.write_bytes(`, `os.replace(`, `os.rename(`, `shutil.`; a planted fixture verb that does `Path(p).write_text(...)` is caught.
- [ ] **Step 2: Run them:** `python3 -m pytest -p no:cacheprovider -q tests/test_box_albert_feedback_file.py tests/test_box_verbs_write_only_through_the_door.py`. Expected: FAIL.
- [ ] **Step 3: Implement the verb**, with its module docstring's first line `File one finding in the albert-feedback ledger, scrubbed and checked for duplicates.`
- [ ] **Step 4: Run them.** Expected: PASS. Then `codescout box albert-feedback` (built binary) lists `- file: File one finding ...`.
- [ ] **Step 5: Update the readme** through `doc(update)`, then `codescout hot-view albert-feedback` still exits 0 with no problems line.
- [ ] **Step 6: Commit** by pathspec: `feat(trackers): albert-feedback box: the file verb, its tests, and commit: new-entries`.

### Task 8: The root index and the `CLAUDE.md` section

**Files:**
- Create: `.codescout/harness.md`
- Modify: `CLAUDE.md` (a section "Boxes", plus a trim of at least the bytes it adds)

**Content:**
- `.codescout/harness.md`: what the harness of this repository is; what under `.codescout/` is committed (`memories/`, `scripts/`, `py/requirements.txt`, `key-space.toml`, `system-prompt.md`, ...) and what is regenerable (the databases, the logs, `state/`; the Python environment is outside the checkout); how to add a verb (a file under `.codescout/scripts/<key>/`, its docstring's first line, its test under `tests/`); and the safety sentences of spec § 11: a verb runs with the user's full rights, and a permission rule that allows every `codescout box` call allows every script in the repository.
- `CLAUDE.md` "Boxes": a box is a folder that teaches its own use; run `codescout box` for the state and `codescout box <key>` before working in a box.

- [ ] **Step 1:** The implementer drafts both texts and the `CLAUDE.md` trim, and writes them to its report. It does not commit.
- [ ] **Step 2: STOP for the operator.** The controller shows the operator the `CLAUDE.md` section and the trim (spec § Open for the operator, item 1). The operator approves or changes the text.
- [ ] **Step 3:** Apply the approved text. Run `scripts/with-slot.sh cargo test --no-default-features --lib claude_md_stays_within_its_byte_budget`. Expected: PASS. Run `codescout key-gate --staged` after staging `.codescout/harness.md`. Expected: exit 0 (the key `harness` is free: no tracked file has that stem on 2026-11-17).
- [ ] **Step 4: Commit:** `docs: the root box index .codescout/harness.md and the Boxes section in CLAUDE.md`.

### Task 9: Gate and live check

- [ ] **Step 1:** `./scripts/gate.sh`. Expected: every lane green. Record the counts.
- [ ] **Step 2 (controller, with the operator):** `./scripts/rb.sh`, the operator types `/mcp`. Then, in this checkout: `codescout box` (state lines; no environment created when none exists), `codescout box albert-feedback` (index, hot view, `file`), and one real `file` run ONLY if the operator has a real finding to file. Check that its commit has the `Session-Id` trailer, holds only the new entry, and left every other index entry unchanged; check the hook time of a one-file commit (spec § To verify).
- [ ] **Step 3:** Announce with `session-bridge:announcing-changes` before the merge: the new command, the readme key, the verb, the `CLAUDE.md` section.
