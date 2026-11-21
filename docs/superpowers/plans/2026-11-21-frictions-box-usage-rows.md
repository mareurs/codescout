---
id: d384dbeaff30e70d
kind: plan
status: draft
title: 'Frictions box, usage rows: implementation plan (plan B of the frictions box design)'
tags:
- frictions
- boxes
- plan
- usage
topic: frictions box
---

# Frictions box, usage rows: Implementation Plan (plan B of the frictions box design)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** every box verb run and every `codescout py` script run leaves one row in `usage.db`, with the exit code, the arguments and the end of the output of a failure, so a failed verb can be debugged and `codescout box frictions recent` can show it.

**Architecture:** the door's recorder (`usage::door::record_call`, lean write, only into an existing `usage.db`) gets a sibling `record_run(root, …)` that builds its project from a directory, so a CLI path that never opens the catalog can use it. `codescout py` writes `call:py` for a script it runs; `codescout box` writes `call:box` for a script verb it runs. A small tee (`src/cli/tee.rs`) passes the child's output through byte for byte and keeps the last 4,096 bytes, which gives the `error_msg` of a failed run. The plan-A Python readers label these rows by key, verb and script.

**Tech Stack:** Rust (`rusqlite`, `std::process`, one thread per teed stream), the existing integration fixtures of `tests/cli_py.rs` and `tests/cli_box.rs`, pytest for the Python readers.

**Spec:** `docs/superpowers/specs/2026-11-21-frictions-box-design.md` (id `99e350847a96cc16`), § 3 and "Testing requirements"; for the core's rows, `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md` § 9 and `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md` Task 6 (session `9052a7f8`, worktree `.worktrees/box-core-part-1-20261121`, not landed when this plan was written). Plan A (`docs/superpowers/plans/2026-11-21-frictions-box-inbox.md`) is done.

## Ruling that changes the spec

Spec § 3 names the rows `box:<key>/<verb>` and `py:<script file name>`. This plan names them **`call:box`** and **`call:py`**, with the key, the verb and the script in `input_json`:

- The core's Task 6 already writes `call:box` for the core verbs, with `input = {"key", "verb", "args"}`. Two shapes for one concept would make every reader know both.
- `door_tool_name` gives every door row the prefix `call:`, and every reader of `tool_calls` already leaves that prefix out: `usage::door::is_door_tool_name` (`db.rs` `query_stats`, `mcp_resources/tool_usage.rs`), and `NOT LIKE 'call:%'` in `scripts/friction-probe.py`, `scripts/probe-predicate-candidates.py` and `scripts/measure-deep-agent-baseline.py`; `scripts/probe_tool_surface.py` and `.codescout/scripts/residuals/measure-usage.py` filter by the same prefix. No reader changes.
- Cost: the rows of different verbs share one `tool_name`; the Python readers read `input_json` to tell them apart (Task 4). Task 5 amends the spec.

## Order and dependencies

- Tasks 1 and 2 are independent of box core part 1. **Task 1's `record_run` is what the core's Task 6 needs** ("stop and report if `record_call` needs a `CurrentProject` that `run` cannot build without the catalog"). Whichever session reaches it first builds it with the signature in Task 1; post a notice to session `9052a7f8` when Task 1 lands.
- Task 3 edits the script-verb arm of `run_a_verb` (`src/cli/boxes/mod.rs`), which part 1 restructures. Start it after part 1's Tasks 1 and 6 are on `experiments`, and re-read `run_a_verb`, `evaluate` and `run_verb_with` first.
- Tasks 4 and 5 follow Tasks 2 and 3.

## Global Constraints

- A row is written through `usage::door` only (`record_run` → `record_call`, the lean write): the database is opened by `db::open_db_door`, and **never created**. No `usage.db` means no row, no file and no error.
- A failure to record goes to `tracing::warn!` and changes nothing the caller prints or returns (as `call_tool` does, `src/cli/call.rs`).
- `tool_name` is `call:box` or `call:py` (`door_tool_name("box")`, `door_tool_name("py")`).
  - `call:box` input: `{"key": <box key>, "verb": <verb>, "args": [<each argument cut to 1,000 characters, a cut one ends with `…`>]}`.
  - `call:py` input: `{"script": <the script's file name, or "-" for stdin>, "args": [<same cut>]}`. The input never holds stdin text.
- Outcome: `success` for exit code 0, else `error`; `error_msg` is `exit code <N>: <reason>`, or `exit code <N>` when there is no reason. The reason is one line of at most 400 characters (`reason_of`, Task 2).
- A box run writes its `call:box` row only: the `codescout py` process the box starts has `CODESCOUT_BOX_KEY` set and writes no `call:py` row. The `call:doc` rows of the verb's own door calls stay as they are.
- `codescout py status`, `sync`, `add` and `clean` write no row; only a script run does.
- The tee changes nothing the agent sees: every byte of the child's stdout and stderr reaches the same stream, in order, including a last line with no newline and bytes that are not UTF-8. A write error to the runner's own stream is ignored (the runner's lines already follow that rule: `eprintln_or_lose` in `src/cli/py/out.rs`).
- The tail kept per stream is 4,096 bytes; the thread drains the pipe until it closes, so a child that writes megabytes never blocks.
- Tests follow the repository's own: `scripts/with-slot.sh cargo test …` for targeted runs; each Rust test names its mutation in a comment (`// mutation: …`, as `tests/cli_call.rs`); `./scripts/gate.sh` before completing Task 5. Commit each task by pathspec, in separate `git add`, `git diff --cached`, `git commit -- <paths>` calls (`docs/conventions/shared-checkout-commit-sequence.md`).
- A file under `docs/trackers/` or `docs/superpowers/` is changed through `codescout call doc`, never by a direct write. Prose and entries are in English.

## Review Focus

1. A verb or script that exits non-zero with no output at all: the row says `exit code N`, not an empty message (Task 2, `a_failing_script_with_no_output_leaves_exit_code_only`).
2. A script killed by a signal: the row records `exit code 137` for SIGKILL and the runner's own exit code is unchanged (Task 2, `a_script_killed_by_a_signal_leaves_an_error_row`).
3. The tee keeps the bytes: a last line with no newline, bytes that are not UTF-8, and 1.5 MB on stderr reach the caller exactly, with no deadlock and a tail of at most 4,096 bytes (Task 2, `the_stderr_the_caller_sees_is_the_scripts_bytes`, and Task 3, `the_verbs_output_reaches_the_terminal_unchanged_in_both_streams`).
4. A `usage.db` that exists but cannot take a row (an empty file), or does not exist: the run's exit code and output are unchanged (Task 2 and Task 3, `…does_not_change_the_run`).
5. A `--body` of 50 KB passed to a verb does not put 50 KB into the row: each argument is cut to 1,000 characters (Task 1, `capped_args_cut_a_long_argument_and_keep_the_rest`; Task 3 repeats it through the binary).

---

### Task 1: `record_run`, the row helpers, and the readers pin

**Files:**
- Modify: `src/usage/door.rs` (helpers and their tests), `src/usage/db.rs` (one test beside `query_stats_keeps_door_rows_apart`)
- Modify: `tests/test_analyze_usage_skill_door_rows.py` (`MIXED` gets one `call:box` and one `call:py` row), `tests/test_box_residuals_measure_usage.py` (the case at the `call:` assertion gets both names)

**Interfaces:**
- Produces, all in `src/usage/door.rs`:
  - `pub fn record_run(root: &Path, tool: &str, input: &Value, started_at: &str, latency_ms: i64, cc_session_id: Option<&str>, result: &anyhow::Result<Value>) -> anyhow::Result<bool>`: builds `CurrentProject { abs_path: root, git_root: lookup_git_root(root) or root, main_root: worktree_main_root(git_root) when `is_linked_worktree(git_root)` else None, umbrella: None }` and returns `record_call(&project, …)`. `Ok(false)` when there is no `usage.db`.
  - `pub fn run_result(code: i32, reason: &str) -> anyhow::Result<Value>`: `Ok(json!({"code": 0}))` for 0, else `Err(anyhow!("exit code {code}: {reason}"))`, or `Err(anyhow!("exit code {code}"))` when `reason` is blank. The reason becomes one line (whitespace runs to one space) cut to 400 characters.
  - `pub fn capped_args(args: &[String]) -> Vec<String>`: each argument of more than 1,000 characters cut to 1,000 and given a final `…`; the others unchanged.

- [ ] **Step 1: Write the failing tests** in the tests module of `src/usage/door.rs`, with its existing helpers for a temp project with a `usage.db` and for a linked worktree (the tests near `record_call` that cover a worktree, read them first):
  - `record_run_writes_a_call_row_in_the_roots_database`: tool `box`, input `{"key":"k","verb":"v","args":[]}` → one row, `tool_name = "call:box"`, `outcome = "success"`, `input_json` equal to the input, `project_root` the root, `cc_session_id` as passed.
  - `record_run_of_a_linked_worktree_writes_to_the_main_checkouts_database`.
  - `record_run_without_a_database_writes_nothing_and_creates_nothing`: returns `Ok(false)`; `usage.db` still does not exist.
  - `a_nonzero_exit_is_an_error_row_with_the_code_and_the_reason`: `run_result(2, "NOT DONE — x")` recorded → `outcome = "error"`, `error_msg = "exit code 2: NOT DONE — x"`; `run_result(1, "  ")` → `exit code 1`; a reason of three lines and 600 characters becomes one line of 400.
  - `capped_args_cut_a_long_argument_and_keep_the_rest`: a 50,000-character argument comes back 1,001 characters long ending in `…`; a 1,000-character one is unchanged.
  In `src/usage/db.rs`: `query_stats_keeps_box_and_py_rows_apart` (rows `call:box`, `call:py` and an MCP `doc` row: `by_tool` and `total_calls` count only `doc`; `stats.door` lists both; `door_calls` is 2).
- [ ] **Step 2: Run them.** `scripts/with-slot.sh cargo test --lib usage::` → the new tests fail to compile (no `record_run`).
- [ ] **Step 3: Implement** the three functions above in `src/usage/door.rs`. `record_run` reuses `lookup_git_root`, `is_linked_worktree` and `worktree_main_root` of `crate::librarian::current_project`; it opens no catalog.
- [ ] **Step 4: Run them.** `scripts/with-slot.sh cargo test --lib usage::` → all pass.
- [ ] **Step 5: Extend the two Python reader tests** with the two new names. `MIXED` in `tests/test_analyze_usage_skill_door_rows.py` gets a `call:box` row and a `call:py` row, and the expected door counts of the tests that read `MIXED` are raised by two, while the MCP counts stay as they are. `test_a_door_call_of_another_tool_stays_out_of_the_mcp_counts` in `tests/test_box_residuals_measure_usage.py` inserts a `call:box` and a `call:py` row too, and its `other_door_calls` count includes them. Run `python3 -m pytest tests/test_analyze_usage_skill_door_rows.py tests/test_box_residuals_measure_usage.py -q` → pass.
- [ ] **Step 6: Commit** by pathspec; then post a notice to session `9052a7f8` (`post_notice(to=…)`): `record_run`'s signature and that Task 6 of its plan can call it.

### Task 2: `codescout py` writes `call:py`, and the tee

**Files:**
- Create: `src/cli/tee.rs` (declared as `pub mod tee;` in `src/cli/mod.rs`, beside `pub mod py;`)
- Modify: `src/cli/py/run.rs` (`perform`, the `Request::Script` arm, and `run_script`)
- Test: `tests/cli_py.rs`; unit tests in `src/cli/tee.rs`

**Interfaces:**
- Produces in `src/cli/tee.rs` (Task 3 uses all of it):
  - `pub enum Sink { Stdout, Stderr }`: where a teed stream is written.
  - `pub struct Tee` with `pub fn start(reader: impl std::io::Read + Send + 'static, sink: Sink) -> Tee` and `pub fn finish(self) -> String`: a thread copies each chunk read to the sink unchanged and keeps the last 4,096 bytes; `finish` joins it and returns the kept bytes as lossy UTF-8 (after the child's pipe is closed, so call it after the child was waited for).
  - `pub fn reason_of(code: i32, stdout_tail: &str, stderr_tail: &str) -> String`: the last line of `stdout_tail` that starts with `NOT DONE` when there is one; else the last three non-empty lines of `stderr_tail` joined by ` | `; else an empty string. Whitespace in the result is one space; cut to 400 characters. (`code` is unused for now and kept for the call sites; do not use it.)
- Consumes: `door::record_run`, `door::run_result`, `door::capped_args` (Task 1); `crate::usage::db::now_timestamp()`.
- Behaviour in `run.rs`: for `Request::Script`, run the script with its stderr piped to a `Tee` (sink `Stderr`); when `CODESCOUT_BOX_KEY` is unset or empty, record one `call:py` row after the run, before returning, with `root = env.root`, `input = {"script": <file name or "-">, "args": capped_args(args)}`, `started_at` taken before the spawn, `latency_ms` of the whole run, `cc_session_id` from `CLAUDE_CODE_SESSION_ID`, and `result = run_result(code, reason_of(code, "", tail))`. A run ended by a signal that reached the runner records `128 + signal`, a runner failure records 70 with the error text as the reason. The function returns exactly what it returned before.

- [ ] **Step 1: Write the failing tests.** Unit tests in `src/cli/tee.rs`: `reason_of_prefers_the_not_done_line_of_stdout`, `reason_of_takes_the_last_three_lines_of_stderr`, `reason_of_cuts_to_400_characters_on_one_line`, `reason_of_is_empty_for_no_output`, `the_tee_passes_bytes_through_and_keeps_only_the_tail` (a reader of 100,000 bytes, a sink replaced by a test writer: every byte arrives, `finish()` is the last 4,096). Integration tests in `tests/cli_py.rs`, with the fixture, the forced `pip` installer and a `with_usage_db(&fx)` and `usage_rows(&fx)` as `tests/cli_call.rs` has them (`codescout::usage::db::open_db(root)` makes the database):
  - `a_script_run_leaves_one_call_py_row_with_its_name_and_arguments`: `hello.py` with arguments `a` and `b c`, `CLAUDE_CODE_SESSION_ID=sess-1` → one row `call:py`, `success`, `cc_session_id = sess-1`, `input_json` `{"args":["a","b c"],"script":"hello.py"}`.
  - `a_failing_script_leaves_an_error_row_with_the_end_of_stderr`: the script prints six lines to stderr and exits 3 → the runner exits 3 and `error_msg` starts `exit code 3: ` and holds the last three lines joined by ` | `.
  - `a_failing_script_with_no_output_leaves_exit_code_only`: `error_msg = "exit code 4"`.
  - `a_script_killed_by_a_signal_leaves_an_error_row`: the script runs `os.kill(os.getpid(), signal.SIGKILL)` → runner exit 137, row `exit code 137`.
  - `a_script_started_by_a_box_leaves_no_py_row`: `CODESCOUT_BOX_KEY=x` in the environment → `usage_rows` is empty.
  - `the_stderr_the_caller_sees_is_the_scripts_bytes`: the script writes `b"last line with no newline \xff\xfe"` to stderr → the runner's stderr ends with exactly those bytes; a second script writes 1,500,000 bytes to stderr → the run ends within 20 s, the runner's stderr holds all of them, and `error_msg` is at most 440 characters.
  - `a_run_with_no_usage_db_writes_none_and_keeps_its_exit_code`.
  - `a_usage_db_that_cannot_take_a_row_does_not_change_the_run`: `.codescout/usage.db` is an empty file → exit code and stdout as without it.
  - `py_status_and_sync_leave_no_row`.
  Each integration test names its mutation in a comment (for example: write the row before the spawn; skip the `CODESCOUT_BOX_KEY` check; drop the pass-through in the tee).
- [ ] **Step 2: Run them.** `scripts/with-slot.sh cargo test --lib cli::tee` and `scripts/with-slot.sh cargo test --test cli_py` → the new tests fail.
- [ ] **Step 3: Implement `src/cli/tee.rs`** (a thread, `Read::read` into a 8 KiB buffer, `write_all` + `flush` to the sink, a ring of the last 4,096 bytes) and wire `run_script`/`perform`. Keep the signal forwarding of `signals::Watch` unchanged: the tee reads the child's pipe, it does not sit between the runner and the signals.
- [ ] **Step 4: Run them** → pass; then `scripts/with-slot.sh cargo test --test cli_py` in full → the existing tests still pass (the tee must not change them).
- [ ] **Step 5: Commit** by pathspec.

### Task 3: `codescout box` writes `call:box` for a script verb (after box core part 1)

**Files:**
- Modify: `src/cli/boxes/run_verb.rs` (`run_verb_with` takes a `tee::Sink` in place of `Stdio` and tees the child's stdout and stderr; `VerbRun` gains `stdout_tail: String` and `stderr_tail: String`; the two callers, `run_verb` and `check.rs`, are updated)
- Modify: `src/cli/boxes/mod.rs` (`run_a_verb`, the script-verb arm: the call of `run_verb::run_and_commit`)
- Test: `tests/cli_box.rs`

**Interfaces:**
- Consumes: Task 2's `tee`; Task 1's helpers.
- Produces: one `call:box` row per run of a script verb, `input = {"key", "verb", "args": capped_args(args)}`, `result = run_result(code, reason_of(code, &ran.stdout_tail, &ran.stderr_tail))` where `code` is what `run_and_commit` returned (a commit step that failed is exit 1, with no reason: the commit text goes to the runner's stderr, not through the tee). A verb the box refuses to start (a missing verb, a name that is not plain) is recorded as `Err(<the refusal>)`. `check` is **not** recorded here: the core's Task 6 records it, and `run_a_verb` sends `check` away before the script arm. The row is written after the verb returned and before `run_a_verb` returns, with the record's failure going to `tracing::warn!`.

- [ ] **Step 1: Write the failing tests** in `tests/cli_box.rs`, in the style of its real-binary tests and of `tests/cli_py.rs` (a project with `.codescout/scripts/<key>/<verb>.py`, the forced `pip` installer, a `usage.db` made by `open_db`):
  - `a_script_verb_run_leaves_one_call_box_row_with_key_verb_and_arguments` (`input_json` `{"args":["--x","two words"],"key":"l","verb":"file"}`, `success`).
  - `a_refused_verb_row_holds_the_not_done_line_of_its_stdout`: the verb prints `NOT DONE — a live entry has this title` and exits 2 → `error_msg = "exit code 2: NOT DONE — a live entry has this title"`.
  - `a_traceback_row_holds_the_end_of_stderr`.
  - `the_py_process_a_box_starts_writes_no_py_row`: the verb calls `codescout.doc.find(...)` once → the rows are one `call:doc` and one `call:box`, no `call:py`.
  - `a_missing_verb_leaves_a_row_with_the_refusal` (`box l nope`: row `error`, `error_msg` holds the refusal text).
  - `the_verbs_output_reaches_the_terminal_unchanged_in_both_streams`: the verb writes `out\n` and `partial` (no newline) to stdout and `err \xff\n` to stderr → the same bytes on the box's stdout and stderr.
  - `a_box_failed_record_does_not_change_the_run` (`usage.db` is an empty file).
  - `a_long_body_argument_is_cut_in_the_row`: `--body` of 50,000 characters → the row's argument is 1,001 characters.
- [ ] **Step 2: Run them.** `scripts/with-slot.sh cargo test --test cli_box` → the new tests fail.
- [ ] **Step 3: Implement** the tee in `run_verb_with` (the verb's stdout goes to `Sink::Stdout`, or to `Sink::Stderr` for the caller that sends it there today) and the record in `run_a_verb`. Update every place that builds or reads `VerbRun` and every call of `run_verb_with`; the existing unit tests in `run_verb.rs` use a stub binary and must keep passing.
- [ ] **Step 4: Run them** → pass; then `scripts/with-slot.sh cargo test --lib cli::boxes` and `scripts/with-slot.sh cargo test --test cli_box` in full.
- [ ] **Step 5: Commit** by pathspec.

### Task 4: the Python readers show the verb

**Files:**
- Modify: `.codescout/scripts/frictions/note.py` (`failed_rows` selects `input_json`; new `tool_label`; the evidence line uses the label; the box's own rows are left out), `.codescout/scripts/frictions/recent.py` (groups by the label)
- Test: `tests/test_box_frictions_note.py`, `tests/test_box_frictions_recent.py` (their `make_db` gets an `input_json` column)

**Interfaces:**
- Produces in `note.py`: `tool_label(tool_name: str, input_json: str | None) -> str`: for `call:box` with an input holding string `key` and `verb`: `call:box <key>/<verb>`; for `call:py` with a string `script`: `call:py <script>`; otherwise `tool_name`; invalid JSON or a missing key gives `tool_name`. `failed_rows` dicts gain `label`. `failed_rows` leaves out the rows of the box `frictions` itself: `NOT (tool_name = 'call:box' AND COALESCE(json_extract(input_json, '$.key'), '') = 'frictions')`. The refusal of `note` for a duplicate title is the box teaching, and attached to the next `note` it would be a loop.
- `recent.py` groups by `(label, family)` and prints the label where it printed the tool name; the evidence block of `note` prints the label in the tool position.

- [ ] **Step 1: Check the SQL JSON function exists** in the Python used here: `python3 -c "import sqlite3; print(sqlite3.connect(':memory:').execute(\"select json_extract('{\\\"a\\\":1}', '$.a')\").fetchone())"` → `(1,)`. If it fails, rule: read `input_json` in Python after the query and over-fetch (`LIMIT` is applied after the filter), and ledger it.
- [ ] **Step 2: Write the failing tests:** `test_a_box_verb_failure_is_labelled_with_its_key_and_verb` (evidence line holds `call:box horizon/add`), `test_a_py_failure_is_labelled_with_its_script`, `test_the_frictions_boxs_own_refusals_are_not_evidence` (a failed `call:box` row of key `frictions` verb `note` is not attached; a failed `call:box` row of key `horizon` is), `test_recent_groups_box_rows_by_verb` (two verbs of one box are two groups), `test_a_row_with_no_input_json_keeps_its_tool_name`, `test_tool_label_of_invalid_json_is_the_tool_name`.
- [ ] **Step 3: Run them** → fail. **Step 4: Implement.** **Step 5: Run** the frictions tests and `tests/test_box_verbs_write_only_through_the_door.py` → pass.
- [ ] **Step 6: Commit** by pathspec.

### Task 5: teaching, the spec amendment and the gate

**Files:**
- Modify (through `codescout call doc`): the frictions design spec `99e350847a96cc16` (an amendment: the row names and why), the frictions readme `ecb69f8d2f1872a9` (`## Verbs`, the `recent` line: it shows failed `call:box` and `call:py` rows by key, verb and script)
- Modify: `docs/PROBES.md` (read its format first: the instrument "usage.db rows of box and py runs" and its blind spots), `.codescout/harness.md` (one sentence in the verbs part: each script verb run and each `codescout py` script run leaves one row)
- Modify (through the `memory` tool): the memory `infra/friction-measurement` (one paragraph: the two row names from the date of the commit, `error_msg` is `exit code N: <last output lines>`, `input_json` holds the arguments cut to 1,000 characters, and the blind spots below)

- [ ] **Step 1: The blind spots to write down:** the reason is at most three stderr lines or one `NOT DONE` line, 400 characters; a commit step that fails after a verb is `exit code 1` with no reason; a verb that prints its refusal on stdout and exits 0 is a success row; a run with no `usage.db` leaves no row; rows exist only from the commit of Task 2 (py) and Task 3 (box).
- [ ] **Step 2: Make the edits** listed under Files; the spec amendment states the ruling at the top of this plan.
- [ ] **Step 3: Run `scripts/with-slot.sh cargo test --lib prompts`** (the prompt surfaces are not touched, so it must stay green) and **`./scripts/gate.sh`** in the background; wait for the wake; every lane exits 0, or each red names a peer's file.
- [ ] **Step 4: Run `./scripts/mutation-probe.sh`** on the guards of this plan (the `CODESCOUT_BOX_KEY` check of Task 2, the pass-through of the tee, the `call:` prefix of the row name) as `docs/PROBES.md` describes, and record the result in the commit message.
- [ ] **Step 5: Commit** by pathspec; post a notice to session `9052a7f8` that `call:box` rows now also come from script verbs, so its Task 6 and this plan write one shape.
