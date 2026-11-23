# Door rows carry the exit code and a client label — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (the operator chose native execution for this work). Steps use checkbox (`- [ ]`) syntax.

**Goal:** A door row of `codescout box` and `codescout py` stores its process exit in `command_exit`, every door row stores `client_name = 'door'`, and the probe reads the class from the column.

**Architecture:** `run_result` returns a typed error that keeps today's text. `record_call` reads the exit from the result and passes it, with the client label, through the existing `MeasurementLinkage`. The probe prefers the column and falls back to the text for rows written before.

**Tech Stack:** Rust (`src/usage/door.rs`, `src/usage/db.rs`), Python 3 standard library (`scripts/friction-probe.py`, `tests/test_friction_probe_door.py`).

**Spec:** `docs/superpowers/specs/2026-11-23-door-rows-exit-and-client-design.md`

## Global Constraints

- No schema change and no migration: `command_exit` and `client_name` exist.
- The stored `error_msg` text stays byte-identical (`exit code N: reason`, or `exit code N`).
- `command_exit` of a door row is NULL when the exit is not known ("not recorded", never "passed"). `Ok(_)` is 0.
- The probe's `run_command` and by-client readers filter on `tool_name = 'run_command'` and `MCP_ROWS`; door rows must stay out of them.
- Commit each finished task at once, by pathspec. Push nothing. Text of the repository is English.
- Rust gate before the work is called done: `./scripts/gate.sh`. Per task, targeted tests: `cargo nextest run -p codescout usage::door` (inside `scripts/with-slot.sh` as the repository documents).

## Review Focus

1. A `codescout call doc` error (not a run): `command_exit` NULL, class `failure` from the text.
2. A row written before this change (`command_exit` NULL, text `exit code 2: ...`): still a refusal.
3. A bare `exit code 2` and `exit code 20`: the column gives 2 → refusal and 20 → failure; no regex is needed.
4. `command_exit = 0` on an `error` outcome cannot occur from the door; if it does, the probe keeps `failure` (outcome wins).
5. The MCP-only sections of the probe (`run_command` failures, calls by client) give the same numbers with door rows in the database.

---

### Task 1: The recorder stores the exit and the client label

**Files:**
- Modify: `src/usage/door.rs` (`run_result`, `record_call`, tests)
- Modify: `src/usage/db.rs` (comments of the `command_exit` and `client_name` migration block only)

**Interfaces:**
- Produces: `pub struct RunExit { pub code: i32, pub reason: String }` in `src/usage/door.rs`, `impl Display` (the text of today), `impl std::error::Error`. `run_result(code, reason)` keeps its signature and returns `Err(anyhow::Error::new(RunExit{..}))` for a non-zero code.
- Produces: door rows with `command_exit` = 0 for `Ok`, = N for a `RunExit`, NULL for other errors; `client_name = 'door'`.

- [ ] **Step 1: Write the failing tests** in `src/usage/door.rs` `mod tests`. Extend `Row` and `rows()` with `command_exit: Option<i64>`. Names and assertions:
  - `a_run_stores_its_exit_code_in_command_exit`: `record_run` with `run_result(2, "NOT DONE — x")`, `run_result(1, "  ")`, `run_result(0, "")` gives `command_exit` `Some(2)`, `Some(1)`, `Some(0)`, and `error_msg` still `exit code 2: NOT DONE — x` / `exit code 1` / `None`.
  - `a_door_error_that_is_not_a_run_has_no_exit`: `call(dir, None, Err(anyhow!("boom")))` gives `command_exit` `None`; `call(..., Ok(json!({})))` gives `Some(0)`.
  - `a_door_row_names_the_door_as_its_client`: `client_name` is `Some("door")` on a success and on an error row. Change the existing assertion in `a_success_writes_one_call_doc_row` (`None, "the door has no MCP client"`) to `Some("door")`.
- [ ] **Step 2: Run them; they fail.** Run: `cargo nextest run -p codescout usage::door` Expected: the three tests FAIL (exit `None`, client `None`).
- [ ] **Step 3: Implement** `RunExit` and the new `run_result`; in `record_call` compute `let exit = match result { Ok(_) => Some(0), Err(e) => e.downcast_ref::<RunExit>().map(|r| i64::from(r.code)) };` and pass `db::MeasurementLinkage { command_exit: exit, client_name: Some("door"), ..Default::default() }` in place of `MeasurementLinkage::default()`. Update the doc comment of `record_call` and the `command_exit` / `client_name` comments in `open_db`: the column now also holds a door run's process exit, and `door` is a client label.
- [ ] **Step 4: Run the tests; they pass.** Run: `cargo nextest run -p codescout usage::door` Expected: all door tests PASS, including `a_nonzero_exit_is_an_error_row_with_the_code_and_the_reason` (the text is unchanged).
- [ ] **Step 5: Mutation check.** Replace `Some(0)` for `Ok` by `None`, and `Some("door")` by `None`, one at a time; each makes a named test fail. Restore both.
- [ ] **Step 6: Commit** `src/usage/door.rs src/usage/db.rs` by pathspec.

### Task 2: The probe reads the class from the column

**Files:**
- Modify: `scripts/friction-probe.py` (`door_class`, `_load_door_rows`, docstrings)
- Modify: `tests/test_friction_probe_door.py` (the `DoorDb` fixture gets a `command_exit` column)
- Modify: `docs/PROBES.md` (the door row)

**Interfaces:**
- Consumes: Task 1's rows. Produces: `door_class(outcome, error_msg, exit=None) -> str`.

- [ ] **Step 1: Write the failing tests** (names and assertions):
  - `door_class("error", "no prefix", 2) == "refusal"`; `door_class("error", "exit code 2: x", 1) == "failure"` (the column wins); `door_class("error", "exit code 2: x", None) == "refusal"` (the text is the fallback); `door_class("error", "x", 20) == "failure"`; `door_class("success", None, 0) == "ok"`; `door_class("error", "x", 0) == "failure"` (the outcome wins).
  - `test_the_class_comes_from_command_exit_when_the_row_has_one`: a row with `command_exit` 2 and `error_msg` `boom` is a refusal in `load_rows(rows="door")`.
  - `test_a_row_before_the_column_still_reads_the_text`: the fixture without the `command_exit` column (the loader already tolerates a missing optional column) gives a refusal from `exit code 2: x`.
  - `test_door_rows_do_not_enter_the_mcp_only_sections`: a database with a door row that has `command_exit` 1 and `client_name` `door` gives the same `run_command_failures_recorded_as_success` and `by_client` JSON as the database without it.
- [ ] **Step 2: Run them; they fail.** Run: `python3 -m pytest tests/test_friction_probe_door.py -q` Expected: the new tests FAIL.
- [ ] **Step 3: Implement.** `DoorDb` gains a nullable `command_exit INTEGER` column and an `exit_code=None` argument to `add`. `_load_door_rows` adds `command_exit` to the optional columns and passes it to `door_class`. `door_class(outcome, error_msg, exit=None)`: non-success, non-error outcome is `other`; otherwise if `exit` is not None, 2 is a refusal and any other value is a failure; else the text rule as today.
- [ ] **Step 4: Run the whole probe suite.** Run: `python3 -m pytest tests/test_friction_probe_door.py tests/test_friction_probe.py -q` Expected: PASS.
- [ ] **Step 5: Update `docs/PROBES.md`** (the door row): the class comes from `command_exit` for rows of a build that stores it, else from the text; say which build (`git log` SHA of Task 1) and that a `call:doc` error has no exit.
- [ ] **Step 6: Commit** the three paths by pathspec.

### Task 3: Gate, live check, notice, ledger

**Files:** none new.

- [ ] **Step 1: Run `./scripts/gate.sh`** in the background; read the tail on the wake. Expected: exit 0. A red that this change did not cause is reported by name.
- [ ] **Step 2: Release build and live check.** `./scripts/rb.sh`, then the operator types `/mcp`. Run `codescout box bugs provenance` (no arguments: a refusal) and read the new row: `sqlite3 .codescout/usage.db "select tool_name, outcome, command_exit, client_name, substr(error_msg,1,30) from tool_calls where tool_name like 'call:%' order by id desc limit 3"`. Expected: `call:box`, `error`, `2`, `door`.
- [ ] **Step 3: Post a notice** (`post_notice`) that door rows now carry `command_exit` and `client_name = 'door'` and that the binary needs `/mcp`.
- [ ] **Step 4: Close the two `door-rows` ledger entries** (exit code, client label) with the commit SHAs, through the box (`codescout box runtime close`).
