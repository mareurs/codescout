---
id: '96b2221d75b930a4'
kind: plan
status: active
title: Python script runner (`codescout py`) implementation plan
tags:
- scripting
- cli
- tool-surface
- ledgers
topic: python script runner
---

# Python script runner (`codescout py`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An agent in any harness with a shell runs a Python script that calls codescout `doc` actions as functions, in an environment that codescout sets up once.

**Architecture:** Two new CLI subcommands and one embedded Python file. `codescout call doc <json>` runs the MCP tool's own `call` on the context the CLI already builds. `codescout py` keeps a virtual environment outside the checkout, in `<state dir>/codescout/venvs/<project key>/` (fix wave 2; it was `.codescout/venv/` until then), and runs a script in it. The Python module `codescout` is a file inside the binary; it only starts `codescout call` and parses JSON.

**Tech Stack:** Rust (`clap`, `tokio`, `serde_json`), Python 3 standard library, `uv` when present and `python3 -m venv` plus `pip` otherwise.

**Spec:** `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (id `b2b59212e0646e0b`). Read it first. § *Amendments from plan reconnaissance* in the spec overrides the older sections where they differ.

## Global Constraints

- Run `./scripts/gate.sh` before a task is called complete. Targeted runs: `scripts/with-slot.sh cargo test …`.
- No gate test uses the network. Gate tests need `python3` and nothing else from Python.
- Tests follow `docs/conventions/test-env-isolation.md`: no `std::env::set_var` in a test. Set variables on the child process.
- No new MCP tool. `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`) is not raised. A red `tool_surface_under_budget` is paid by a trim.
- A write goes through `codescout call` and the project write lock. The Python module writes no file.
- Agent-facing text (help, guide, server instructions) states the current situation only, with no history.
- Work in a worktree (`superpowers:using-git-worktrees`). On any commit in the main checkout, follow `docs/conventions/shared-checkout-commit-sequence.md`: stage by path, read `git diff --cached --name-only`, commit by pathspec, `Session-Id:` trailer.
- A test and the change that makes it fail land in one commit.
- Linux and macOS. Windows is not tested in this plan.
- Fixed names: `CODESCOUT_BIN`, `CODESCOUT_PROJECT`, `CODESCOUT_PY_INSTALLER` (`uv` or `pip`, an override), runner failure exit code `70`, stderr prefix `codescout py:`.

## What reconnaissance established (2026-11-17)

Read these before Task 1. Each was read in code today.

- The MCP server and the CLI build the same context type. `try_build_runtime_with` (`src/librarian/adapter.rs:27`) and `open_ctx` (`src/cli/mod.rs:66`) both end in `librarian::build_tool_context_with` (`src/librarian/mod.rs:406`).
- The MCP path is `LibrarianAdapter::call` (`src/librarian/adapter.rs:335`). Before the inner `call` it runs `artifact::preflight` and `guard_worktree_write` for a `doc` call that can write, and it derives a per-call context. The door cannot run `guard_worktree_write`: that guard needs the server's agent state.
- `is_write` for librarian tools is a method of the private `LibrarianAdapter` (`adapter.rs:436`). It defines reads as a closed set.
- `doc` has a parameter alias: `query` and `q` mean `semantic` (`LibrarianAdapter::param_aliases`). Without it, `query` is dropped and `find` returns unfiltered rows. The dispatcher applies aliases with `normalize_params(input: &mut Value, aliases: AliasMap) -> Vec<Correction>` (`src/tools/core/param_alias.rs:59`).
- The server renders a recoverable error as `{"ok": false, "error": <message>, "hint": <hint>}` (`select_error_render`, `src/server.rs:3088`). A librarian tool raises `LibrarianRecoverableError { message, hint: Option<String> }`.
- The audit actor comes from the environment: `CODESCOUT_SESSION_ID`, then the harness session variables (`resolve_actor`, `src/librarian/catalog/audit/mod.rs:346`). A child of `run_command` inherits them.
- Every `run_command` spawn calls one function: `invocation_context::apply_to_shell` (`src/tools/invocation_context.rs:163`; callers at `run_command/inner.rs:108`, `:453`, `:768` and `interactive.rs:79`). It then calls `provenance_fence_context::apply_to_shell`, where the formatter path rebuilds the environment.
- Guides: `GUIDE_TOPICS` (`src/prompts/mod.rs:430`), `PULL_ONLY_GUIDE_TOPICS` (`:460`), `topic_body` with `include_str!("guides/<topic>.md")` (`:875`).
- The self-ignore pattern is `write_self_ignore` (`src/sqlite_vec_ext.rs:83`): a `.gitignore` that holds `*`.
- Process-level CLI tests exist: `tests/cli_doc.rs`, `tests/cli_write_lock.rs`, `tests/cli_trackers.rs`. They run the real binary and set `LIBRARIAN_DB` on the child. Model the new tests on them.
- `usage.db` has `tool_calls.input_json` (`src/usage/db.rs:58`). I did not check that `run_command` fills it.

## Review Focus

1. **A script runs inside a linked git worktree.** A reasonable person expects the write to land in that worktree, or a refusal that names the reason. It must never land silently in the main checkout. Test in Task 1.
2. **A script passes `query=` to `doc.find`.** It must mean `semantic`, as on MCP, and never return unfiltered rows. Test in Task 1.
3. **The door gets input that is not a JSON object** (bad JSON, an array, empty stdin). It prints the `ok: false` object, exits 1 and takes no lock. Test in Task 1.
4. **A package install fails** (a misspelt name in the manifest). No stamp is written, the exit code is 70, and the installer's own error text reaches stderr. Test in Task 3.
5. **No usable Python on the machine.** Exit 70 and one line that names what was looked for (`uv`, `python3`). Test in Task 3.

---

### Task 1: The generic door `codescout call`

**Files:**
- Create: `src/cli/call.rs`, `tests/cli_call.rs`
- Modify: `src/cli/mod.rs` (add `pub mod call;`), `src/main.rs` (`Commands::Call`, dispatch beside `Commands::Doc` at `:583`), `src/librarian/adapter.rs:297-520` (extract two free functions), `src/librarian/tools/artifact.rs:99` (`advertised_actions` becomes `pub(crate)`)

**Interfaces:**
- Consumes: `cli::open_ctx`, `cli::read_at_or_stdin`, `cli::write_lock::take`, `librarian::tools::all_tools`, `tools::param_alias::normalize_params`.
- Produces:

```rust
// src/librarian/adapter.rs — bodies moved out of LibrarianAdapter, which now delegates
pub(crate) fn librarian_call_is_write(tool_name: &str, input: &Value) -> bool;
pub(crate) fn librarian_param_aliases(tool_name: &str) -> crate::tools::param_alias::AliasMap;

// src/cli/call.rs
pub const CALLABLE_TOOLS: &[&str] = &["doc"];
#[derive(Debug, clap::Args)]
pub struct CallArgs {
    pub tool: String,
    /// A JSON object, `@<file>`, or `-` for stdin.
    pub input: Option<String>,
    #[arg(long)] pub schema: bool,
    #[arg(long)] pub project: Option<PathBuf>,
}
pub(crate) struct Outcome { pub code: i32, pub stdout: String }
pub(crate) async fn call_tool(ctx: &ToolContext, tool: &str, raw_input: &str) -> Outcome;
pub async fn run(args: CallArgs) -> anyhow::Result<()>;   // prints Outcome.stdout, exits with Outcome.code when not 0
```

`call_tool` does these steps in this order, and stops at the first failure: refuse a tool that is not in `CALLABLE_TOOLS` (the error lists them); parse `raw_input` and refuse anything that is not a JSON object; apply `normalize_params` with `librarian_param_aliases(tool)`; when `librarian_call_is_write(tool, &input)` is true, take the lock with `write_lock::take(ctx, "call <tool>.<action>")`; call the inner tool's `call(ctx, input)`. Success: `stdout` is the result as one line of JSON, `code` 0. Any failure: `stdout` is `{"ok":false,"error":…}` with `"hint"` when a `LibrarianRecoverableError` carries one, `code` 1. `--schema` prints the inner tool's `input_schema()` and opens no context.

- [ ] **Step 1: Write the failing refactor guard.** In the tests of `src/librarian/adapter.rs`, add `librarian_call_is_write_matches_the_adapter` that, for each input below, asserts the free function equals the adapter's `is_write`: `doc` with `find`, `create`, `append_entry`, `event_list`, an unknown action, no action; `librarian` with `status`, `doctor`, `doctor` plus `fix`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib librarian_call_is_write_matches_the_adapter`. Expected: does not compile, `librarian_call_is_write` not found.
- [ ] **Step 3: Extract** the two functions. `LibrarianAdapter::is_write` and `::param_aliases` become one-line delegations. Keep the long doc comment on the free function.
- [ ] **Step 4: Run** the same command, then `scripts/with-slot.sh cargo test --lib is_write_call_classifies_librarian_surface`. Expected: both PASS.
- [ ] **Step 5: Write the failing door tests** in `tests/cli_call.rs`, with the repo-and-catalog setup of `tests/cli_doc.rs`:

```rust
#[test] fn a_read_action_prints_the_tools_json_and_exits_0()            // call doc '{"action":"find","kind":"spec"}' → object with "count" and "items"
#[test] fn create_then_get_round_trips_through_the_door()              // create returns "id"; get with that id returns the title
#[test] fn append_entry_through_the_door_allocates_an_id()             // on a prose ledger fixture: response id matches ^F-\d+$
#[test] fn an_unknown_tool_is_refused_with_the_allow_list()            // exit 1; error contains "doc"
#[test] fn input_that_is_not_an_object_is_refused()                    // "[1]", "{", "" each: exit 1, stdout parses, ["ok"]==false
#[test] fn a_recoverable_error_carries_its_hint()                      // {"action":"update","id":"<known>","dry_run":true} → ["hint"] is a string
#[test] fn query_is_an_alias_of_semantic()                             // {"action":"find","query":"x"} with no embedder → exit 1 and the error names the embedding service; never an unfiltered "items"
#[test] fn a_write_waits_for_the_lock_and_names_the_holder()           // as tests/cli_write_lock.rs: hold the lock, call create → exit 1, error contains the holder label
#[test] fn a_read_does_not_take_the_lock()                             // hold the lock, call find → exit 0
#[test] fn a_write_records_the_doc_action_audit_verb()                 // after create: newest catalog_audit row for tbl 'artifact' has verb 'doc.create' (query shape: audit/mod.rs test set_audit_verb_reaches_subsequent_rows)
#[test] fn a_write_records_the_session_actor()                         // child env CODESCOUT_SESSION_ID=sid-door → actor 'codescout:sid-door'
#[test] fn schema_prints_the_input_schema_without_a_project()          // call doc --schema in an empty dir → JSON with ["properties"]["action"]
#[test] fn a_write_from_a_linked_worktree_lands_in_that_worktree()     // git worktree add; call create --project <worktree>; the file exists under the worktree and not under the main checkout
```

- [ ] **Step 6: Run** `scripts/with-slot.sh cargo test --test cli_call`. Expected: FAIL, `unrecognized subcommand 'call'`.
- [ ] **Step 7: Implement** `src/cli/call.rs` and the `Commands::Call(CallArgs)` variant. The help text of the variant says: which tools are callable, that the input is the MCP tool's argument object, the three input forms, the output contract (exit 0 and the result, or exit 1 and `{"ok":false,…}`), and `--schema`.
- [ ] **Step 8: Run** `scripts/with-slot.sh cargo test --test cli_call`. Expected: PASS. **If `a_write_from_a_linked_worktree_lands_in_that_worktree` fails, stop and report**: the worktree overlay needs a design decision, not a patch.
- [ ] **Step 9: Commit** `feat(cli): codescout call runs an MCP librarian tool's own call (doc only)`.

### Task 2: The helper module

**Files:**
- Create: `src/cli/py/codescout.py`, `tests/test_py_helper_module.py`
- Create: `src/cli/py/mod.rs` with only `pub(crate) const MODULE_TEXT: &str = include_str!("codescout.py");` and the step-lock test; add `pub mod py;` to `src/cli/mod.rs`

**Interfaces:**
- Consumes: the door's contract from Task 1; `artifact::advertised_actions()`.
- Produces (Python, standard library only):

```python
class CodescoutError(Exception):      # attributes: exit_code: int, error: str, hint: str | None, stderr: str
def call(tool: str, **args): ...      # runs [BIN, "call", tool, "-", "--project", PROJECT] with json.dumps(args) on stdin
def run(*argv: str): ...              # runs [BIN, *argv]; returns parsed stdout, or the text when it is not JSON
def hot_view(key: str) -> dict: ...   # runs hot-view <key> --json; returns the object for exit 0 and for exit 2 with JSON
class _Doc:                           # one method per advertised action, each: def <action>(self, **args): return call("doc", action="<action>", **args)
    def find_iter(self, *, page: int = 200, **filters): ...   # yields items; pages with offset until a page is shorter than `page`
doc = _Doc()
```

`BIN` is `os.environ["CODESCOUT_BIN"]`; `PROJECT` is `os.environ["CODESCOUT_PROJECT"]`. A missing variable raises `CodescoutError` whose text says to run the script with `codescout py`. The module docstring holds one four-line example and the failure contract. Each `_Doc` method has a one-line docstring.

- [ ] **Step 1: Write the failing Python tests** in `tests/test_py_helper_module.py`. Load the module by path with `importlib.util.spec_from_file_location`. Use a stub binary: a Python script written into `tmp_path` that records its argv and stdin to a file and prints the JSON and exit code that the test configured through a file beside it.

```python
def test_call_sends_action_and_args_on_stdin():        # doc.append_entry(id="a", title="t") → argv[1:4]==["call","doc","-"], stdin=={"action":"append_entry","id":"a","title":"t"}
def test_call_passes_the_project():                    # "--project" then CODESCOUT_PROJECT in argv
def test_success_returns_the_json_unchanged():         # stub prints {"count":0,"items":[],"hints":{}} → equal dict
def test_failure_raises_with_error_and_hint():         # stub exits 1 with {"ok":false,"error":"e","hint":"h"} → exit_code 1, error "e", hint "h"
def test_failure_without_json_keeps_stderr():          # stub exits 2, empty stdout, stderr "boom" → error contains "boom"
def test_find_iter_pages_until_a_short_page():         # stub returns 2 items, then 1, with page=2 → 3 items, offsets 0 and 2
def test_hot_view_returns_the_not_shown_object():      # stub exits 2 with {"shown":false,"not_shown":"r"} → returned, not raised
def test_missing_environment_names_codescout_py():     # no CODESCOUT_BIN → CodescoutError mentioning "codescout py"
```

- [ ] **Step 2: Run** `python3 scripts/python-tests.py --lane light -- tests/test_py_helper_module.py` (see `scripts/python-tests.py --help` for the selector form). Expected: FAIL, file not found.
- [ ] **Step 3: Write `src/cli/py/codescout.py`.**
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Write the step-lock test** in `src/cli/py/mod.rs`: `the_module_has_a_method_for_every_advertised_doc_action` asserts, for each name in `advertised_actions()`, that `MODULE_TEXT` contains `"    def {name}(self, **args):"`; a second assertion fails for a `_Doc` method (other than `find_iter`) that is not an advertised action.
- [ ] **Step 6: Run** `scripts/with-slot.sh cargo test --lib the_module_has_a_method_for_every_advertised_doc_action`. Expected: PASS (18 actions). To see it fail first, delete one method, run, restore.
- [ ] **Step 7: Commit** `feat(py): the codescout helper module, embedded in the binary`.

### Task 3: The environment

**Files:**
- Create: `src/cli/py/env.rs` (its tests live in its own `#[cfg(test)]` module)
- Modify: `src/cli/py/mod.rs` (`mod env;`)

**Interfaces:**
- Consumes: `MODULE_TEXT`; `write_lock::lock_root_for(start, git_root)` (`src/cli/write_lock.rs:32`); `agent::write_guard::acquire_write_guard` (call shape: `write_lock::take_at`, `src/cli/write_lock.rs:81`).
- Produces:

```rust
pub(crate) struct PyEnv { pub root: PathBuf, pub container: PathBuf, pub venv: PathBuf, pub lib: PathBuf, pub stamp: PathBuf, pub manifest: PathBuf }
impl PyEnv {
    pub(crate) fn resolve(start: &Path) -> Self;      // root = lock_root_for(start, git toplevel of start); start itself when it is not in a git repository
    pub(crate) fn python(&self) -> PathBuf;           // the one place that knows bin/python versus Scripts\python.exe
}
pub(crate) enum Installer { Uv(PathBuf), Pip(PathBuf) }    // Pip holds the python3 it found
pub(crate) fn detect_installer(path: Option<&OsStr>, forced: Option<&str>) -> anyhow::Result<Installer>;
pub(crate) fn expected_stamp(manifest: &[u8], module_text: &str) -> String;   // hex sha256 over a format tag, the manifest bytes and the module text
pub(crate) fn is_current(env: &PyEnv) -> bool;            // file reads only
pub(crate) fn ensure(env: &PyEnv, installer: &Installer) -> anyhow::Result<()>;   // nothing when current; else sync
pub(crate) fn sync(env: &PyEnv, installer: &Installer) -> anyhow::Result<()>;
pub(crate) fn add(env: &PyEnv, installer: &Installer, packages: &[String]) -> anyhow::Result<()>;
pub(crate) struct Status { pub venv: PathBuf, pub installer: String, pub python: Option<String>, pub current: bool, pub declared: usize, pub legacy_venv: Option<PathBuf>, pub refused: Option<String> }   // `status --json`: the last two keys only when set (a legacy `.codescout/venv/`; why a not-current environment is refused, so the next run fails)
pub(crate) fn status(env: &PyEnv, installer: Option<&Installer>) -> Status;
```

Layout, fixed:

| Path | Content |
|---|---|
| `<state>/codescout/venvs/<key>/` | the container, outside every checkout (`<state>` is `$XDG_STATE_HOME`, else `~/.local/state`; `<key>` is the first 16 hex characters of SHA-256 over the canonical root); `<state>` is resolved once on unix, links included (a dotfile manager may link `~/.local`), and the resolved directory must be a real directory the user owns; `codescout`, `venvs` and the container are never resolved: a link there is refused. `venvs` and the container are made 0700 and must stay private; `<state>/codescout` (shared with the MCP server, which makes it with the user's umask) must be a real directory the user owns. Each is checked before the next is made in it |
| `<container>/env/` | the virtual environment |
| `<container>/lib/codescout.py` | `MODULE_TEXT` |
| `<container>/stamp` | `expected_stamp(…)` |
| `<container>/setup.lock` | the setup lock (also taken by `codescout py clean`) |
| `<root>/.codescout/py/requirements.txt` | the manifest, committed; absent means empty |

Rules the signatures do not fix:

- `sync` holds the setup lock (timeout 300 seconds), re-checks `is_current` after it has the lock, removes `env/` and `stamp`, creates the venv, installs the manifest when it has a non-comment line, writes `lib/codescout.py`, and writes `stamp` last.
- Commands. `Uv`: `uv venv <env>` then `uv pip install --python <env python> -r <manifest>`. `Pip`: `<python3> -m venv --without-pip <env>`; before the first install only, `<env python> -m ensurepip`; then `<env python> -m pip install -r <manifest>`. An empty manifest therefore needs no network and no `ensurepip`.
- `add` installs the packages into the current environment first. On success it appends each one to the manifest as its own line (skipping a line that is already there) and rewrites the stamp. On failure the manifest is unchanged.
- Installer output goes to stderr. Nothing in this file writes to stdout.
- `detect_installer`: `forced` (`uv` or `pip`) wins; else `uv` when on `path`; else `python3`; else an error that names both.

- [ ] **Step 1: Write the failing tests** in the test module of `env.rs`. They need `python3`. Each test builds its `Installer` with `detect_installer(<real PATH>, Some("pip"))`, so no test reads or sets a process variable. The two install-failure tests run `ensurepip`, which is offline but must exist in the machine's Python:

```rust
#[test] fn sync_creates_the_env_the_module_and_the_stamp()
#[test] fn ensure_does_nothing_when_the_stamp_matches()             // the env python's mtime is unchanged after a second ensure
#[test] fn a_changed_manifest_makes_the_env_not_current()
#[test] fn a_changed_module_text_makes_the_env_not_current()        // expected_stamp differs for a different module text
#[test] fn a_failed_install_leaves_no_stamp()                       // manifest line "./no-such-dir-zz" (a local path, so it fails with no network) → Err, no stamp, the error text contains the installer's message
#[test] fn two_syncs_at_once_leave_one_good_env()                   // two threads call sync; both Ok; is_current
#[test] fn add_does_not_touch_the_manifest_when_the_install_fails()
#[test] fn a_sync_writes_nothing_into_the_checkout()                // git status --porcelain --ignored in a temp repo is empty (was the_container_is_ignored_by_git before fix wave 2)
#[test] fn the_root_is_the_write_lock_root()                        // start in a subdirectory → PyEnv.root == lock_root_for(...)
#[test] fn no_python_and_no_uv_is_an_error_that_names_both()        // detect_installer(Some(empty dir), None)
#[test] #[ignore = "needs uv on PATH; run by hand and in Task 7"] fn sync_with_uv_creates_the_env()
```

- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::py::env`. Expected: does not compile.
- [ ] **Step 3: Implement `env.rs`.**
- [ ] **Step 4: Run** the same command. Expected: PASS, one ignored.
- [ ] **Step 5: Commit** `feat(py): a per-project Python environment under .codescout/venv, set up once`.

### Task 4: The runner `codescout py`

**Files:**
- Create: `src/cli/py/run.rs`, `tests/cli_py.rs`
- Modify: `src/cli/py/mod.rs` (`PyArgs`, `run`), `src/main.rs` (`Commands::Py`)

**Interfaces:**
- Consumes: everything Task 3 produces.
- Produces:

```rust
pub const RUNNER_FAILURE_EXIT: i32 = 70;
#[derive(Debug, clap::Args)]
pub struct PyArgs {
    #[arg(long)] pub project: Option<PathBuf>,
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)] pub rest: Vec<String>,
}
pub async fn run(args: PyArgs) -> anyhow::Result<()>;
pub(crate) fn self_exe() -> anyhow::Result<PathBuf>;   // current_exe, without a trailing " (deleted)" (same rule as resolve_mux_binary, src/lsp/manager.rs:464)
```

`rest[0]` decides: `add` (the rest are packages), `sync`, `status` (accepts `--json`), `-` (the script is on stdin), anything else is a script path, nothing is a usage error with exit 2. A script whose name is one of the three words is run as `./add`.

Running a script: `ensure`, then start `<env python> <script-or-"-"> <args…>` with inherited stdin, stdout and stderr, in the caller's working directory, with `CODESCOUT_BIN = self_exe()`, `CODESCOUT_PROJECT = env.root`, and `PYTHONPATH = <lib>` followed by any existing value. The command exits with the script's exit code. Any failure of the runner itself prints `codescout py: <reason>` on stderr and exits 70.

- [ ] **Step 1: Write the failing tests** in `tests/cli_py.rs` (real binary, `CODESCOUT_PY_INSTALLER=pip` on the child, a temp git repo):

```rust
#[test] fn a_script_file_runs_and_its_stdout_and_exit_code_pass_through()   // print("hi"); raise SystemExit(3) → stdout "hi\n", code 3
#[test] fn a_script_on_stdin_runs()                                         // py - with "print(1+1)" on stdin → "2\n"
#[test] fn arguments_reach_the_script()                                     // py s.py a "b c" → sys.argv[1:] == ["a","b c"]
#[test] fn the_script_can_import_the_helper_and_call_the_door()             // from codescout import doc; print(doc.find(kind="spec")["count"]) → a number, code 0
#[test] fn setup_messages_go_to_stderr_not_stdout()                         // first run: stdout is exactly the script's output
#[test] fn the_second_run_does_no_setup()                                   // stderr of the second run is empty
#[test] fn a_project_root_with_a_space_works()
#[test] fn a_runner_failure_exits_70_with_the_prefix()                      // PATH holds neither uv nor python3 → code 70, stderr starts "codescout py:" and names both
#[test] fn a_failed_install_exits_70_and_shows_the_installers_error()       // manifest line "./no-such-dir-zz"
#[test] fn status_json_has_exactly_the_documented_keys()                    // venv, installer, python, current, declared (+ legacy_venv, refused when set)
#[test] fn no_arguments_is_a_usage_error_with_exit_2()
#[test] fn a_script_error_is_not_a_runner_failure()                         // raise ValueError → code 1, no "codescout py:" line
```

- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --test cli_py`. Expected: FAIL, `unrecognized subcommand 'py'`.
- [ ] **Step 3: Implement.** The help text of `Commands::Py` gives the five forms, the three environment variables a script receives, the exit-code contract, and the sentence "This is not a sandbox: a script has your full rights."
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --test cli_py`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(cli): codescout py runs a script in the project's Python environment`.

### Task 5: `codescout` is reachable inside `run_command`

**Files:**
- Create: `src/tools/self_path.rs`
- Modify: `src/tools/mod.rs` (module line), `src/tools/invocation_context.rs:163` (`apply_to_shell`), `src/tools/run_command/inner.rs:520` (`classify_slow_command`)

**Interfaces:**
- Produces:

```rust
/// A directory that holds one entry, `codescout`, a link to `exe`. Created on first use. None on any failure.
pub(crate) fn link_dir_for(exe: &Path, cache_root: &Path) -> Option<PathBuf>;   // <cache_root>/codescout/self-bin/<hex of a hash of exe>/codescout
pub(crate) fn link_dir() -> Option<&'static Path>;                              // OnceLock over link_dir_for(self_exe, the user cache directory)
pub(crate) fn path_with(dir: &Path, current: Option<&OsStr>) -> OsString;       // dir first; no duplicate when dir is already first
```

`invocation_context::apply_to_shell` sets `PATH` to `path_with(dir, <the command's own PATH if set, else the process PATH>)` **before** it calls `provenance_fence_context::apply_to_shell`. The formatter path rebuilds the environment after that, so its sanitised `PATH` is unchanged. When `link_dir()` is `None`, nothing changes.

- [ ] **Step 1: Write the failing tests** in `src/tools/self_path.rs`:

```rust
#[test] fn the_link_dir_holds_exactly_one_entry_that_resolves_to_the_exe()
#[test] fn the_link_dir_is_outside_any_directory_passed_as_the_checkout()   // it is under cache_root
#[test] fn a_second_call_reuses_the_directory()
#[test] fn an_unwritable_cache_root_gives_none()
#[test] fn path_with_puts_the_dir_first_and_keeps_the_rest_in_order()
#[test] fn path_with_does_not_repeat_a_dir_that_is_already_first()
```

and in the tests of `src/tools/invocation_context.rs`: `apply_to_shell_puts_the_self_link_dir_first_on_path` (build a `tokio::process::Command`, apply, read `PATH` back with `as_std().get_envs()`).

- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib self_path`. Expected: does not compile.
- [ ] **Step 3: Implement.** Add `|| lower.contains("codescout py ")` to the `python script` arm of `classify_slow_command`, with a test line in its existing test.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib self_path`, then `scripts/with-slot.sh cargo test --lib provenance_fence_context`. Expected: PASS, and `native_formatter_sanitizes_the_actual_shell_environment` passes **unchanged**. If it needs an edit, stop and report.
- [ ] **Step 5: Commit** `feat(run_command): the child finds codescout on PATH through a one-entry link directory`.

### Task 6: Teaching surface

**Files:**
- Create: `src/prompts/guides/scripting.md`
- Modify: `src/prompts/mod.rs` (`GUIDE_TOPICS`, `PULL_ONLY_GUIDE_TOPICS`, `topic_body`), the `get_guide` schema enum (find it from `GUIDE_TOPICS`' users), the server-instructions source (`src/prompts/README.md` names the file and the cap)

**Interfaces:**
- Consumes: the commands of Tasks 1 and 4.
- Produces: `get_guide("scripting")`.

Decisions:

- The topic is **pull-only**. Its entry in `PULL_ONLY_GUIDE_TOPICS` gives the reason: "no tool call is a reliable sign that a script would be better; the server instructions point to it".
- The guide is at most 2,000 bytes. It holds: when to use a script (three or more dependent `doc` calls, or a filter over many rows); the two commands (`codescout py -`, `codescout py add <pkg>`); one example that pages with `doc.find_iter`, filters, and prints one line; the return contract (the tool's JSON, unchanged); the failure contract (`CodescoutError` with `error` and `hint`); `help(codescout)` and `codescout call doc --schema` as the references; the sentence that a script has the user's full rights; and the convention that a one-off script goes on stdin while a script worth keeping is committed under `.codescout/scripts/`.
- One line joins the "Deeper guidance" list of the server instructions: `- "scripting" — many doc calls in one: codescout py`.
- Read `src/prompts/README.md` first, for the rule on `ONBOARDING_VERSION`, and follow it.

- [ ] **Step 1: Add the topic to `GUIDE_TOPICS` only**, then run `scripts/with-slot.sh cargo test --lib every_guide_topic_is_triggered_xor_declared_pull_only`. Expected: FAIL, the topic is neither triggered nor declared.
- [ ] **Step 2: Add** the guide file, the `topic_body` arm, the pull-only entry, the enum value and the server-instructions line.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib every_guide_topic_is_triggered_xor_declared_pull_only`, `scripts/with-slot.sh cargo test --lib tool_surface_under_budget`, and `scripts/with-slot.sh cargo test --lib prompts::`. Expected: PASS. If `tool_surface_under_budget` is red, print the map with `scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`, trim that many characters from a description, and do not raise the budget. If the server-instructions cap is red, shorten the new line; do not raise the cap.
- [ ] **Step 4: Commit** `feat(prompts): the scripting guide, pull-only, named in the server instructions`.

### Task 7: End-to-end check, then the gate

**Files:**
- Modify: `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md` (through `doc(update)`: a `## Resume` line that the door stamps the verb and the `doc <verb>` commands still do not)

- [ ] **Step 1: Run** `./scripts/gate.sh`. Expected: green on all lanes. A red lane that this branch did not cause is reported with its test names, not fixed here.
- [ ] **Step 2: Run the ignored uv test** by hand: `scripts/with-slot.sh cargo test --lib sync_with_uv_creates_the_env -- --ignored`. Expected: PASS on a machine with `uv`.
- [ ] **Step 3: Build and reload.** `./scripts/rb.sh`, then ask the operator for `/mcp`. This step needs the operator.
- [ ] **Step 4: From a live session, through `run_command`,** in a scratch git repository under the session scratchpad (never in this checkout): `codescout py status --json --project <scratch>`; then a script on stdin that creates a lifecycle collection and one entry in it with `doc.create(...)` (take the argument shape from the tests of `src/librarian/tools/create_lifecycle.rs`), reads the entry back with `doc.get`, and prints its title. Expected: the title, exit 0, and no line of setup text on stdout.
- [ ] **Step 5: Count the run** in `usage.db`: one `tool_calls` row for `run_command` whose `input_json` contains `codescout py`. Record whether `input_json` is filled; project 2's measurement depends on it.
- [ ] **Step 6: Update the bug file and the spec status** (`doc(update)` on `b2b59212e0646e0b`: status line "built"), commit, and announce the change to the other sessions (`session-bridge:announcing-changes`): a new binary, two new subcommands, and a changed `PATH` in `run_command` children.

## Not in this plan

- Project 2 (removing `doc` actions from the MCP surface).
- A second callable tool in `CALLABLE_TOOLS`.
- A persistent Python session.
- Routing the `codescout doc <verb>` commands through the door (bug `a90527442fa36089`).
- Windows.
