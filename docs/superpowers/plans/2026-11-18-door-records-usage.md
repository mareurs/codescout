---
id: '75731fd1bcd73696'
kind: plan
status: draft
title: 'The door records usage: Implementation Plan'
---

# The door records usage: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a call through `codescout call doc` (and so every `codescout.doc.*` call of a script or a box verb) writes one row in the `tool_calls` table of the project's `usage.db`, so that its count, latency and failures can be read per action.

**Architecture:** a new module `src/usage/door.rs` writes one row with a lean write (R10 to R13): `open_db_door` and the shared `insert_record` in `src/usage/db.rs`. `src/cli/call.rs` times the lock and the tool call, then hands the result to that module. The row has its own tool name, `call:doc`, so every existing query over `doc` through MCP keeps its meaning. Recording is best effort and never changes stdout or the exit code. Tasks 1 to 3 built the first version with the server's heavy open; its measured cost (R7) led to Task 5 (the lean write) and Task 6 (the second whole-branch review's fix wave); both are recorded as rulings here and in the commits of the branch. Task 3 steps 1 to 4 (`measure-usage.py`) stay parked. The measurements, the reader audit and the SDD ledger are kept in `docs/research/2026-11-19-door-usage-measurement-1-the-first-limit-fails.md`, `-measurement-2-where-the-cost-goes.md`, `-measurement-3-the-lean-write-and-the-bounded-log.md`, `-usage-db-reader-audit.md` and `-sdd-ledger.md` (all `docs/research/2026-11-19-door-usage-...`).

**Tech Stack:** Rust, rusqlite, serde_json, anyhow; Python 3 (pytest) for the `measure-usage` verb.

**Spec:** the decision entry [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]] (step 1), the finding [[2026-11-18-a-doc-call-through-the-door-leaves-no-row-in-usage-db]], and `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (the door is `src/cli/call.rs`). The question that fixed the order is [[2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which]].

## Global Constraints

- No change to the MCP tool surface. `TOOL_SURFACE_CHAR_BUDGET` stays 57_574 and the test `tool_surface_under_budget` must stay green.
- No new table and no new column. `open_db` creates exactly two tables, and a test pins that set (`analyze_usage_clear_step_names_exactly_the_tables_open_db_creates`).
- The door never creates `usage.db` (R9). It writes a row only into a database that is already a file.
- stdout of `codescout call` is one JSON value. A recording problem goes to stderr through `tracing` and never changes stdout or the exit code (`src/cli/call.rs` module doc, "Output contract").
- Tests that start `codescout` hand the environment to the child with `Command::env` and never set it on the test process (`docs/conventions/test-env-isolation.md`).
- Every code commit subject ends with `(door usage, Task N)`. Nothing is pushed. Nothing reaches `experiments` before the operator says so.
- Write all text in English.

## Rulings made while writing this plan

Each ruling says what it costs if it is wrong. The executor records further rulings in the SDD ledger.

- **R1 The row's tool name is `call:doc`, not `doc`.** The decision entry guessed a mark in `client_name`. A mark there would put door rows under `tool_name = 'doc'`, and three readers would silently change meaning: `query_stats` (`src/usage/db.rs`, `GROUP BY tool_name`) would mix the in-process door latency into the p50 and p99 of `doc` through MCP; the verb `measure-usage` counts `tool_name = 'doc'` as "doc through MCP"; `scripts/probe_tool_surface.py` divides surface cost by the calls of a tool. A separate name keeps all three correct by construction. Cost if wrong: a reader that wants both populations adds one `OR`. `client_name` stays NULL for door rows.
- **R2 What is recorded.** The call from the lookup of the tool to its result, including the wait for the project write lock. A lock refusal is a failed call, and the rule of the decision entry watches failed calls. Not recorded, and a test pins each as no row: `--schema`, an uncallable tool, input that is not a JSON object, a `workspace` key. Cost if wrong: failed calls that never reached the tool are invisible.
- **R3 Identity.** `cc_session_id` is the value of `CLAUDE_CODE_SESSION_ID` when it is set and not empty, else NULL. It is one value per process tree: a parent and its subagents share it (the field doc in `src/usage/mod.rs` says the same of the server). `session_id` is `door-<pid>`. Cost if wrong: door rows of subagents attribute to their parent session.
- **R4 Where the row goes (amended twice, 2026-11-19).** The door's project is its lock root (`write_lock::lock_root`: the nearest directory with `.codescout/project.toml`, else the git root), which `codescout py` passes as `--project`. The database is `<db root>/.codescout/usage.db`, where the db root is `worktree_main_root(lock root)` else the lock root (the server's rule), and the column `project_root` holds the lock root. A sub-project with its own `project.toml` and database writes into its own database and never falls back to the enclosing one. When `current_project` is `None` nothing is recorded. The first text of this ruling copied the server's rule on `CurrentProject.abs_path`, which in the door is the working directory, so a call from a subdirectory wrote no row; the second used `git_root` and sent a sub-project's rows to the repository root's database. A workspace member that the server finds from a manifest has no `project.toml`, so its rows land in the enclosing project's database (bug file `2026-11-19-the-door-and-codescout-py-write-a-workspace-members-rows-into-the-enclosing-projects-usage-db`).
- **R5 Classification has one site.** The error arm of `classify_content_result` moves into `classify_error(&anyhow::Error)`, and both the server path and the door call it. A recoverable error is bridged first (`bridge_recoverable_error`, idempotent: it downcasts to the librarian type and returns anything else unchanged). Cost if wrong: none beyond the refactor's own risk, which its existing tests cover.
- **R6 `err_family` uses the tool name `doc`**, not `call:doc`, so a failure classifies as it does through MCP.
- **R7 The cost limit (replaced after the measurement, 2026-11-19).** The first limit, 15 ms on a `get`, failed: the heavy write costs 1.6 to 2.2 times the old door because the door is the last connection on `usage.db` and pays five fsyncs (WAL header, directory, commit, WAL and database at close); `open_db` and its probes cost about 0.6 ms. The limit that holds: the median added by the row is at most `max(+10 ms, +25 % of the old door's median on the same machine)`, measured with and without a connection kept open; the added latency under a lock holder is at most the 250 ms busy timeout plus 100 ms; stdout and exit code are identical to the old door in every call. Evidence: [[2026-11-19-the-door-row-costs-33-to-195-ms-per-call-on-a-small-scratch]] and [[2026-11-19-the-door-row-costs-fsync-not-the-open-five-fsyncs-per-call]].
- **R8 The unit of a session is the root session.** `cc_session_id` holds `<session>` for a main session and `<session>/<agent>` for a subagent (verified 2026-11-18 on `usage.db`: 131 ids in the window are 52 root sessions). A door row never has a suffix: `CLAUDE_CODE_SESSION_ID` is one value per process tree (R3). Any count of sessions over door rows and MCP rows must reduce the MCP ids to the part before the `/`, or the two sides do not compare. Cost if wrong: door sessions look few next to MCP sessions.
- **R9 The door never creates the database.** It writes a row only when `<db_root>/.codescout/usage.db` is already a file. This repository ignores `/.codescout/usage.db`, `-wal` and `-shm` in its `.gitignore`. In another project, the activation of the server writes the ignore, and the door does not. A door that created the file would leave three untracked files in a project where the server never ran. The runner spec and the box spec both list that as an anti-goal ([[tracker-organization-session-log:F-11]]). Cost if wrong: a project where the server never ran has no door rows. Not verified: that another project ignores `usage.db-wal` and `usage.db-shm`. The only ignore writer found in the code is the one for `private-memories/`; since the lean write leaves the `-wal` and `-shm` files on disk after a door call (R13), a project that ignores only `usage.db` shows them as untracked.

- **R10 The door's write is lean (2026-11-19, the operator's choice after R7 failed).** `record_call` opens the existing database with `open_db_door` (`src/usage/db.rs`): open without the create flag, a 250 ms busy timeout, `wal_autocheckpoint = 0`, no checkpoint at close, and a sync mode that follows the log: `NORMAL` when `usage.db-wal` exists and is larger than 0 bytes at open (a restarted log header is synced), `OFF` otherwise. No directory creation, no `CREATE`, no column probe, no migration, no backfill, no sweep, no pika probe. The server's `open_db` owns the schema.
- **R11 One INSERT.** `insert_record` is the only `INSERT INTO tool_calls`; `write_record` (the server's path) calls it and then runs the pika probe and the retention sweep. The door calls only `insert_record`.
- **R12 The log stays bounded.** After a successful INSERT, when the log is larger than `DOOR_WAL_CHECKPOINT_BYTES` (4 MiB, about 230 door rows), the door runs `PRAGMA synchronous = FULL` and `PRAGMA wal_checkpoint(TRUNCATE)` with a zero busy timeout, best effort: it never waits for readers and never turns a written row into an error. The log path comes from the connection's own database path (a symlinked `usage.db`). Without it, 5000 doors with no connection open leave 90 MB of log and a door of 1.85 times the old one.
- **R13 Accepted costs (the operator's choice).** After an OS crash the door rows written after the server's last synced commit may be lost; SQLite does not promise integrity with a sync mode below `FULL` after an OS crash (reasoned from its documentation and source, not tested); a window remains in which a door opens against an empty log, a writer's 1000-page write triggers a passive checkpoint of everything during the door's lock wait, and the door's INSERT restarts the log unsynced; `usage.db-wal` and `usage.db-shm` stay on disk after a door call; a tool that copies only `usage.db` misses the newest rows; a door that finds the lock held for more than 250 ms drops its row (stderr warning, answer unchanged, no line in `usage-dropped-rows.log`, see the bug file `2026-11-19-a-dropped-door-row-leaves-no-line-in-usage-dropped-rows-log`); a database with a schema older than the INSERT gets no row and a warning; while a reader pins an old snapshot the log grows past the limit.

## Review Focus

Failure modes the spec implies and no task states first. Each has its test in the task that owns the code.

1. `usage.db` cannot be written (a directory in its place, a read-only file): the call still prints its result and exits as before. Task 2.
2. `CLAUDE_CODE_SESSION_ID` is set to an empty string: the column is NULL, not an empty string. Task 1.
3. Eight doors run at once on one project: eight rows, eight successes (WAL and a 5 s busy timeout). Task 2.
4. A door call from a linked worktree: the row lands in the main checkout's `usage.db` with the worktree path in `project_root`. Task 2.
5. A recoverable refusal and a plain error get different outcomes (`recoverable_error`, `error`), because the failed-call rate is the number the decision watches. Tasks 1 and 2.
6. A project with no `usage.db` (the server never ran there): the door creates no file, and the call answers as before. Tasks 1 and 2.

---

### Task 1: Share the error classification and write a door row

**Files:**
- Modify: `src/usage/mod.rs` (extract `classify_error`; declare `pub(crate) mod door;`)
- Create: `src/usage/door.rs`
- Test: `src/usage/door.rs` (`#[cfg(test)] mod tests`), `src/usage/db.rs` (one test beside `query_stats_counts_correctly`)

**Interfaces:**
- Consumes: `db::open_db(&Path) -> Result<Connection>`, `db::write_record(...)` (the signature in `src/usage/db.rs`; `BufferLinkage` and `MeasurementLinkage` derive `Default`), `db::BuildProvenance::current()`, `db::now_timestamp() -> String`, `crate::util::path_security::worktree_main_root(&Path) -> Option<PathBuf>`, `extract_friction_target(&Value) -> Option<String>`, `db::normalize_err_family(&str, &str) -> Option<&'static str>`.
- Produces, for Task 2:
  - `pub(crate) fn classify_error(e: &anyhow::Error) -> (&'static str, String)` in `src/usage/mod.rs`: the outcome (`"recoverable_error"` when `e` downcasts to `crate::tools::RecoverableError`, else `"error"`) and `e.to_string()`.
  - `pub fn door_tool_name(tool: &str) -> String` in `src/usage/door.rs`: `"call:<tool>"`.
  - `pub fn record_call(project_root: &Path, tool: &str, input: &Value, started_at: &str, latency_ms: i64, cc_session_id: Option<&str>, result: &anyhow::Result<Value>) -> anyhow::Result<bool>` in `src/usage/door.rs`. `project_root` is the `abs_path` of the project. The database root is `worktree_main_root(project_root)` or `project_root`. When `<db_root>/.codescout/usage.db` is not a file, it writes nothing and returns `Ok(false)` (R9). Otherwise it opens the database, writes one row and returns `Ok(true)`. A failure is returned as an `Err`, not hidden.

- [ ] **Step 1: Write the failing tests in `src/usage/door.rs`.** The fixture is a tempdir with an empty `.codescout/usage.db` file in it (`open_db` creates the tables in an empty file). A helper `rows(root) -> Vec<Row>` opens `usage.db` read-only and selects `tool_name, outcome, error_msg, err_family, input_json, cc_session_id, session_id, project_root, latency_ms, started_at, client_name, overflowed`. Tests:
  - `a_success_writes_one_call_doc_row`: result `Ok(json!({"id":"x"}))`, input `{"action":"get","id":"x"}`, session `Some("s1")`, latency 7. Assert one row; `tool_name == "call:doc"`; `outcome == "success"`; `input_json` parses to the input; `cc_session_id == "s1"`; `session_id` starts with `door-`; `project_root` equals the root as a string; `latency_ms == 7`; `client_name` is NULL; `overflowed == 0`.
  - `a_recoverable_error_is_told_from_a_plain_error`: two calls, `Err(RecoverableError::with_hint("m","h").into())` then `Err(anyhow!("boom"))`. Assert outcomes `recoverable_error` and `error`, and `error_msg` `m` and `boom`.
  - `a_librarian_recoverable_error_counts_as_recoverable`: `Err(LibrarianRecoverableError::new("m"))` passed unbridged by the caller. Assert the row says `recoverable_error`. This pins that `record_call` bridges, so it does not depend on Task 2 doing it.
  - `the_err_family_is_derived_with_the_underlying_tool_name`: a message with a known family (take one from the first rules of `normalize_err_family`, for example one starting `File writes are disabled for this project`). Assert `err_family == normalize_err_family("doc", msg)` and that it is `Some`. Limit, to write in the test's comment: if no rule depends on the tool name, replacing `"doc"` by `"call:doc"` in the code survives this test.
  - `an_empty_session_id_is_null`: `Some("")` gives a NULL `cc_session_id`; `None` also.
  - `a_failure_to_write_is_returned`: write the bytes `not a sqlite file` into `.codescout/usage.db`; assert `record_call` returns `Err`.
  - `no_database_means_no_row_and_no_file`: a tempdir with no `.codescout/usage.db`. Assert `Ok(false)`, and that neither `.codescout/usage.db` nor `.codescout/` exists afterwards.
  - `a_linked_worktree_writes_into_the_main_checkout`: write the `.git` file of the worktree as the tests `a_regular_dot_git_pointer_is_still_read` and `a_relative_pointer_is_resolved_against_the_worktree_root` do (`src/util/path_security.rs`): `gitdir: <main>/.git/worktrees/<name>`. Put the empty `usage.db` file in the main checkout's `.codescout/`. Assert the row is in the main checkout's db and `project_root` is the worktree path.

  In `src/usage/db.rs` add `query_stats_keeps_door_rows_apart`: `insert_call(&conn, "doc", 100, "success", false)` and `insert_call(&conn, "call:doc", 5, "success", false)`; assert `by_tool.len() == 2`, and that the `doc` row has `p50_ms == 100`.

- [ ] **Step 2: Run them and see them fail.** Run: `scripts/with-slot.sh cargo test --lib usage:: -- --nocapture`. Expected: a compile error naming the missing module `door`.

- [ ] **Step 3: Extract `classify_error` in `src/usage/mod.rs`.** Move the body of the `Err(e)` arm of `classify_content_result` into `classify_error`, and make that arm call it. Behaviour does not change. Its existing tests are the check.

- [ ] **Step 4: Implement `door_tool_name` and `record_call` in `src/usage/door.rs`.** Approach: bridge the error with `bridge_recoverable_error` on a borrowed result by matching `Err(e)` and calling `classify_error` on the bridged value. Because `bridge_recoverable_error` takes the error by value, convert with `downcast_ref::<LibrarianRecoverableError>()` into a host `RecoverableError` for classification only, and keep the stored `error_msg` equal to the message. Fill `write_record` this way: `tool_name = door_tool_name(tool)`; `overflowed = false`; `build = db::BuildProvenance::current()`; `project_sha = None`; `session_id = format!("door-{}", std::process::id())`; `input_json = serde_json::to_string(input).ok()`; `output_json = None`; `cc_session_id` filtered for empty; `friction_target = extract_friction_target(input)` only when the outcome is not `success`; `overflow_tokens = None`; `err_family = normalize_err_family(tool, &msg)` for an error; `project_root` as a string; `started_at = Some(started_at)`; `agent_id = None`; `BufferLinkage::default()`; `effect_class = None`; `MeasurementLinkage::default()`.

- [ ] **Step 5: Run the tests and see them pass.** Run: `scripts/with-slot.sh cargo test --lib usage::` and `scripts/with-slot.sh cargo test --lib the_recorder_never_assumes_a_clean_build`. Expected: PASS. The second test scans `src/usage/mod.rs` for a build-sha name, so do not name that environment variable in new comments.

- [ ] **Step 6: Mutate once per site.** Check each of these makes a test fail, and write the result in the ledger: remove the empty-string filter; use `"call:doc"` instead of `"doc"` for `err_family` (a survivor is the stated limit); drop the bridging; write `client_name`; write the main-root path instead of `worktree_main_root`.

- [ ] **Step 7: Commit.** `feat(usage): a door call is written as a call:doc row (door usage, Task 1)`.

---

### Task 2: Record from `call_tool`

**Files:**
- Modify: `src/cli/call.rs` (`call_tool`; new private `run_tool` and `outcome_of_result`)
- Test: `tests/cli_call.rs`

**Interfaces:**
- Consumes: `usage::door::record_call`, `usage::db::now_timestamp`, `ToolContext.current_project: Option<Arc<CurrentProject>>` with `abs_path`.
- Produces: `call_tool(ctx: &ToolContext, tool: &str, raw_input: &str) -> Outcome` with the same signature (its only caller is `outcome_of`, `src/cli/call.rs:194`) and the same stdout and exit codes.

- [ ] **Step 1: Write the failing integration tests in `tests/cli_call.rs`.** Add a helper `usage_rows(fx) -> Vec<(String, String, Option<String>, String)>` (tool name, outcome, cc session, input json) that opens `<project>/.codescout/usage.db` read-only, and a helper `with_usage_db(fx)` that creates an empty `.codescout/usage.db`. Every test below calls `with_usage_db` first unless it says otherwise (R9). Use the file's `fixture` and `door`. Tests:
  - `a_door_call_leaves_one_call_doc_row`: `create_spec` then a `get`. Assert two rows named `call:doc`; both `success`; the `input_json` of the second holds `"action":"get"`; the `usage.db` has no row named `doc`.
  - `a_failed_call_is_a_failed_row`: a `get` of an unknown id exits 1. Assert one row with outcome `error` and the same stdout as before the change (the test already compares it with `printed`).
  - `the_session_id_comes_from_the_environment`: run the door with `.env("CLAUDE_CODE_SESSION_ID", "sess-9")` on the `Command`; assert the row's `cc_session_id == "sess-9"`; run once without it (the `codescout` helper removes it) and assert NULL.
  - `a_call_refused_at_the_lock_is_a_failed_row`: reuse the setup of the existing lock test (`hold_the_lock`). Assert exit code 1 and one row with outcome `error`.
  - `calls_refused_before_the_tool_leave_no_row`: `--schema`, an uncallable tool name, input `[1]`, and an input with `workspace`. Assert the table has no row.
  - `a_broken_usage_db_does_not_change_the_answer`: write the bytes `not a sqlite file` into `.codescout/usage.db`. Assert exit 0 and the same stdout as a clean run, and stderr naming `usage`.
  - `eight_doors_at_once_answer_and_every_row_is_written_or_reported`: eight threads each run a `get`; assert eight exit codes 0, the same stdout in every door, at least one row, and rows written plus rows reported lost on stderr equal to eight (a door may drop its row after 250 ms, R13).
  - `a_door_call_from_a_linked_worktree_writes_into_the_main_checkout`: the main checkout and a worktree directory beside it. The worktree's `.git` is a file `gitdir: <main>/.git/worktrees/wt`, the shape the tests in `src/util/path_security.rs` use, so no `git` binary is needed. Call `with_usage_db` on the main checkout. Run the door with `--project <worktree>`. Assert the row is in the main checkout's `usage.db` and its `project_root` is the worktree. If the door does not resolve that hand-made worktree as a project, use a real `git worktree add` instead and write the reason in the ledger.
  - `a_project_without_a_usage_db_gets_none`: do not call `with_usage_db`. Run a `create` and a failing `get`. Assert the same exit codes and stdout as before the change, and that the listing of `.codescout` has no name that starts with `usage.db`.

- [ ] **Step 2: Run them and see them fail.** Run: `scripts/with-slot.sh cargo test --test cli_call`. Expected: the new tests FAIL (zero rows); the old tests PASS.

- [ ] **Step 3: Implement.** Split the tail of `call_tool` into `async fn run_tool(ctx: &ToolContext, tool: &str, input: Value) -> anyhow::Result<Value>` (the write lock, then `inner.call(ctx, input)`, unchanged). In `call_tool`, after the checks that return early: take `started_at = now_timestamp()` and an `Instant`; call `run_tool`; read `CLAUDE_CODE_SESSION_ID` once; when `ctx.current_project` is `Some`, call `record_call` and on `Err` emit `tracing::warn!` with the reason; then build the `Outcome` from the result with `outcome_of_result(&anyhow::Result<Value>) -> Outcome`, which prints the value for `Ok` and, for `Err`, bridges and renders as `failure_of` does today. `failure_of` stays for the early failures. The `input` passed to `record_call` is the value after `normalize_params`, the one the tool saw.

- [ ] **Step 4: Run them and see them pass.** Run: `scripts/with-slot.sh cargo test --test cli_call` and `scripts/with-slot.sh cargo test --test cli_doc`. Expected: PASS, with no change in the old assertions.

- [ ] **Step 5: Mutate once per site.** Move the `record_call` call before the lock; skip the `Err` arm; record on the early-failure paths; make a write error panic. Each must fail at least one test. Record the survivors.

- [ ] **Step 6: Commit.** `feat(cli): codescout call records its calls in usage.db (door usage, Task 2)`.

---

### Task 3: Readers of `tool_calls`

**Ownership (2026-11-18, from session `305b2f32`, which built the verb):** two defects are open in `measure-usage`: it counts `cc_session_id` values as sessions, and it counts `run_command` rows that only mention a phrase as runs (68 of 139 rows). The operator told that session to let time pass before the fix. Steps 1 to 4 edit that file, so they wait for that fix, or the two sessions agree first who edits it. The door section uses the unit of R8. Steps 5 to 7 do not touch that file.

**Files:**
- Modify: `.codescout/scripts/residuals/measure-usage.py`, `tests/test_box_residuals_measure_usage.py`, `docs/PROBES.md` (the `usage.db` rows)
- No change expected: the other readers, unless the audit finds one.

**Interfaces:**
- Consumes: rows with `tool_name = 'call:doc'` from Task 2.
- Produces: a measurement entry that reports `doc` through MCP and `doc` through the door in separate sections.

- [ ] **Step 1: Write the failing tests in `tests/test_box_residuals_measure_usage.py`**, using the file's row helper. `the_door_rows_are_a_section_of_their_own`: rows `doc` x3 and `call:doc` x2 (actions `get` and `create`, two sessions, one `error`). Assert the rendered body has a section for the door with `2 calls`, the by-action lines, `1 failed`, and the MCP section still says `3 calls`. `the_mcp_count_is_unchanged_by_door_rows`: the same `doc` rows with and without `call:doc` rows give the same MCP section. `a_database_with_no_door_rows_says_none`.

- [ ] **Step 2: Run them and see them fail.** Run: `python3 -m pytest tests/test_box_residuals_measure_usage.py -q`. Expected: the new tests FAIL.

- [ ] **Step 3: Implement in `measure-usage.py`.** Add to `measure()` the door counts (`tool_name = 'call:doc'`: calls, distinct `cc_session_id`, by action, calls with `outcome != 'success'`) and a section in `render()`. Keep the existing wording of the MCP section. Add to the "cannot see" list: the door records calls that reach the tool; a call refused before it, or a run that never starts, is not a row. Update the module docstring.

- [ ] **Step 4: Run them and see them pass.** Run: `python3 -m pytest tests/test_box_residuals_measure_usage.py tests/test_box_verbs_write_only_through_the_door.py -q`. Expected: PASS.

- [ ] **Step 5: Audit the other readers.** The readers found by `grep -E "(FROM|JOIN) tool_calls"` in `src/`, `scripts/`, `.codescout/scripts/` and `tests/` are: `src/usage/db.rs`, `src/usage/mod.rs`, `src/server.rs`, `src/server/{workspace_pin_tests,exit_rows_tests,native_context_tests}.rs`, `src/legibility/mod.rs`, `scripts/friction-probe.py`, `scripts/measure-deep-agent-baseline.py`, `scripts/probe-predicate-candidates.py`, `scripts/probe_tool_surface.py`, `scripts/probe_librarian_scope.py`, `scripts/extract-kotlin-tcs.py`, `scripts/measure/{archive,join}.py`, `scripts/measure_buffer_misuse.py`, `scripts/probe_entry_read_grain.py`, `scripts/probe_il3_refusals.py`, `scripts/post-index-change-stage-log.sh`. Not searched: hidden directories and the `claude-plugins` repository (the skill `analyze-usage` lives there). For each one, read its query, run it against a scratch db that holds one `call:doc` row, and put it in one class: unaffected (selects other tool names); shows the new name as its own row (a `GROUP BY tool_name`); must change (a rate or latency over all tools that the door would distort). Change only the third class, with a test. File the table as one `finding` entry in the stream `residuals` with `codescout box residuals add`, and name the two places not searched.

- [ ] **Step 6: Update `docs/PROBES.md`.** One sentence in the `usage.db` rows: since this change the table also holds `call:doc` rows, written by `codescout call`; a rate "over all tools" includes them unless it filters.

- [ ] **Step 7: Commit.** `feat(box): measure-usage reports doc through the door apart from doc through MCP (door usage, Task 3)`.

---

### Task 4: Measure, gate, close the bookkeeping

**Files:**
- Modify: `docs/trackers/ledgers/horizon/` (the decision entry, by `doc(update)`), `docs/trackers/streams/residuals/` (the finding about the door)
- No code.

- [ ] **Step 1: Measure the cost.** Build the branch in release (`scripts/with-slot.sh cargo build --release --bin codescout`; the script prints the leased target path). Run ten `codescout call doc '{"action":"get","id":"[[horizon]]"}'` with the installed binary and ten with the new one, alternating, on the same project. Report the medians. Pass when the limit of R7 holds (the ratio limit, the lock-holder bound and identical answers). The first measurement against the former 15 ms limit failed and led to R10 to R13; the measurements of the lean write are in `docs/research/2026-11-19-door-usage-measurement-2-where-the-cost-goes.md` and `...-measurement-3-the-lean-write-and-the-bounded-log.md` and in the residuals entries named in R7. If a measurement fails, report the number and stop: the fix is a design decision (a different write, a deferred write), not a tuning.

- [ ] **Step 2: File the measurement** with `codescout box residuals add` (kind `measurement`): command, window, both medians, and what it cannot see (one host, a warm file cache, a project of this size).

- [ ] **Step 3: Run the gate.** Run: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` detached to a log, on the merged tree (below). Expected: FMT, CLIPPY, LEAN and DEFAULT exit 0, and Python light 0. The gate does not run the heavy Python suites, `server-stack` or the local ONNX path; say so in the report.

- [ ] **Step 4: Landing, on the operator's word only.** Merge `experiments` into the branch in a scratch worktree, gate that exact commit, check the peers' staged files, `git merge --ff-only`, remove the worktree with `scripts/worktree-remove.sh`, delete the branch. Then `./scripts/rb.sh` and `/mcp`.

- [ ] **Step 5: Live check after the rebuild.** Run `codescout call doc '{"action":"get","id":"[[horizon]]"}'`, then `sqlite3 -readonly .codescout/usage.db "select tool_name, outcome, cc_session_id from tool_calls order by id desc limit 1"`. Expected: `call:doc|success|<the session id>`. Then run `codescout box residuals measure-usage --dry-run` and read the door section.

- [ ] **Step 6: Close the bookkeeping.** `doc(update)` the decision entry: step 1 done, with the SHA and the patch-id. Close the finding about the door in `residuals` (`done`, with the same). Post a session-bridge notice: other sessions now see `call:doc` rows in `usage.db`.

---

## After the last task (controller)

- The decision entry's next step is answer A, the nine unused actions. Its rule item 4 can now be measured for them: failed `call:doc` rows per action.
- The idea [[2026-11-18-one-shared-add-verb-for-every-box]] and the direction [[2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes]] are not changed by this plan.
- Step 2 of the decision is not only a deletion. The door shares the `action` enum with the MCP schema, so a deleted action is refused at the door too (see the decision entry). Step 2 needs its own plan, with one function that gives the advertised schema without the nine actions.

## Not checked while writing this plan

- Whether any reader of `usage.db` exists outside the paths listed in Task 3 Step 5.
- The code that writes the `.gitignore` on activation. It was read only through the doc of the pin fix in `src/agent/mod.rs`. Whether that ignore covers `-wal` and `-shm` is not checked.
- Whether `usage.db` rows from many door processes at once stay cheap on a slow disk (Task 2 runs eight at once on a fast one).
- The server's construction of `UsageRecorder` in `src/server.rs` (a line-range read was refused over a symbol and the body was not read). This plan does not touch it.
- The claim of session `305b2f32` that the door finds the `doc` tool through `all_tools()` and not through the MCP registry (`src/librarian/tools/mod.rs`). It decides step 6 of the decision, not this plan.
