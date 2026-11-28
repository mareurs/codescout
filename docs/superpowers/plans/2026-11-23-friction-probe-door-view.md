---
id: '0bed5f2cb8945604'
kind: plan
status: draft
title: 'Friction probe door view: implementation plan'
---

# Friction probe door view: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `scripts/friction-probe.py --rows door` measures box verbs, `codescout py` scripts and door calls: rates, refusal against failure, recovery, before and after a cutoff, and adoption by other sessions.

**Architecture:** A normaliser turns each `call:%` row of `usage.db` into the row shape the probe's analyses already take (unit as `tool_name`, class, nested mark, `cc_session_id` as the session key). The existing analyses then run unchanged. `compare_split` has its arithmetic extracted so door mode can feed it. No Rust, no recorder change.

**Tech Stack:** Python 3 standard library (`sqlite3`, `argparse`), unittest style as in `tests/test_friction_probe.py`.

**Spec:** `docs/superpowers/specs/2026-11-23-friction-probe-door-view-design.md`

## Global Constraints

- `--rows mcp` is the default and its output (text and `--json`) stays byte-identical to today's: the [[2026-08-15-tool-usage-investigation:TU-7]] calibration (`--calibrate`) must still pass.
- The probe opens the database read-only (`mode=ro`) and writes nothing.
- A class comes from the exit code only: `exit code 2` is `refusal`; any other exit, or an error with no prefix, is `failure`; a success row is `ok`. `NOT DONE` text is never a marker.
- A row with no `started_at` is never nested. Identical intervals are not nested.
- The new tests live in `tests/test_friction_probe_door.py`; the probe is loaded by path with `importlib.util.spec_from_file_location` for unit tests and run as a subprocess with `--json` for end-to-end ones.
- Commit each finished task at once, by pathspec. The Python light lane (`python3 scripts/python-tests.py --lane light`) runs once before the work is called done.
- Text of the repository is English.

## Review Focus

1. A door row with `started_at` NULL: counted, not nested.
2. Two door calls of one conversation that overlap without one containing the other (parallel sibling calls): both counted. A strictly contained sibling is mislabelled nested; the docstring says so and a test pins the rule as written.
3. A `call:doc` error with no `exit code` prefix, and an error row whose `error_msg` is NULL: class `failure`, no crash.
4. A root verb (null key) gives `call:box/-/<verb>`; `call:py` with script `-` gives `call:py/-`; NULL or malformed `input_json` falls back to the plain `tool_name`.
5. `--exclude-session` for the only session that used a unit removes the unit from `--adoption`; an empty door corpus exits 1 with a message, as the MCP mode does.

---

### Task 1: The door row normaliser

**Files:**
- Modify: `scripts/friction-probe.py` (new functions beside `signature`; `load_rows` gains parameters)
- Create: `tests/test_friction_probe_door.py`

**Interfaces:**
- Produces: `door_unit(tool_name: str, input_json: str | None) -> str`; `door_class(outcome: str, error_msg: str | None) -> str` (`"ok" | "refusal" | "failure"`); `door_message(error_msg: str | None, root: str | None) -> str`; `mark_nested(rows: list[dict]) -> int` (sets `row["nested"]`, returns how many); `load_rows(db, days, session_key, rows="mcp", include_nested=False, unit=None)` returning the same keys as today plus `unit`, `cls`, `nested`, with `tool_name` replaced by the unit in door mode.

- [ ] **Step 1: Write the failing tests** in `tests/test_friction_probe_door.py` (a `DoorFixture` that builds a `tool_calls` table with the columns `id, tool_name, called_at, started_at, outcome, err_family, error_msg, input_json, session_id, cc_session_id, codescout_sha, codescout_dirty`):
  - `test_unit_of_a_box_row_names_key_and_verb`: `door_unit("call:box", '{"key":"bugs","verb":"edit","args":[]}') == "call:box/bugs/edit"`; a null key gives `"call:box/-/repoint"`.
  - `test_unit_of_py_and_doc_rows`: `call:py` with `{"script":"-","args":[]}` gives `"call:py/-"`; `call:doc` with `{"action":"find"}` gives `"call:doc/find"`, without an action `"call:doc"`.
  - `test_unit_falls_back_to_the_tool_name_when_input_is_null_or_malformed`.
  - `test_class_comes_from_the_exit_code_not_from_not_done_text`: `("error","exit code 2: a live entry already has this title")` is `refusal`; `("error","exit code 1: git commit refused")` is `failure`; `("error","unknown action 'help'")` and `("error", None)` are `failure`; `("success", None)` is `ok`.
  - `test_message_loses_the_exit_prefix_and_the_project_path`: `door_message("exit code 2: in entry `/p/docs/x.md` of box", "/p") == "in entry `<project>/docs/x.md` of box"`.
  - `test_a_contained_interval_of_the_same_conversation_is_nested`, `test_overlapping_but_not_contained_is_not_nested`, `test_another_conversation_or_a_missing_started_at_is_not_nested`, `test_identical_intervals_are_not_nested` (Review Focus 1 and 2).
  - `test_load_rows_door_returns_units_classes_and_cc_session_as_the_key` and `test_load_rows_mcp_is_unchanged` (same keys and values as before for a fixture with `call:` rows present: they stay out).
- [ ] **Step 2: Run** `python3 -m pytest tests/test_friction_probe_door.py -q -p no:cacheprovider`. Expected: FAIL (`AttributeError`: the functions do not exist).
- [ ] **Step 3: Implement** the four functions and extend `load_rows`: door mode reads `tool_name LIKE 'call:%'` with `started_at` and `input_json`, sets `skey` to `cc_session_id` else `session_id`, replaces `tool_name` by the unit and `error_msg` by `door_message`, drops nested rows unless `include_nested`, and filters by `unit` prefix. `mark_nested` sorts by `started_at` and tests strict containment within one `cc_session_id`; its docstring names the false positive of a contained sibling call. `MCP_ROWS` stays; add `DOOR_ROWS = "tool_name LIKE 'call:%'"` with a comment.
- [ ] **Step 4: Run** the same command. Expected: PASS. Then `python3 -m pytest tests/test_friction_probe.py -q -p no:cacheprovider`. Expected: PASS (unchanged).
- [ ] **Step 5: Commit** both files: `feat(probe): friction-probe door-row normaliser: unit, class from the exit code, nested rows by interval`.

### Task 2: `--rows door` reports

**Files:**
- Modify: `scripts/friction-probe.py` (`main`, a `class_table` function)
- Test: `tests/test_friction_probe_door.py`

**Interfaces:**
- Consumes: `load_rows(..., rows="door")` (Task 1).
- Produces: flags `--rows {mcp,door}` (default `mcp`), `--unit PREFIX`, `--include-nested`; `class_table(rows) -> list[dict]` with keys `unit, calls, ok, refusal, failure`, sorted by calls; in door mode the report has `rows: "door"`, `nested_excluded: int`, `class_table`, `session_key_note` (the text that says the accuracy of `cc_session_id` on door rows is not measured), and the existing keys `coverage_by_tool`, `immediate_repeat`, `calls_to_recovery`, `error_runs`; it has no `run_command_failures_recorded_as_success` and no `by_client`.

- [ ] **Step 1: Write the failing tests** (end to end, subprocess with `--json`): `test_door_report_counts_classes_per_unit` (the fixture has `bugs/close` with 2 ok, 1 refusal, 1 failure); `test_door_report_leaves_out_nested_rows_and_counts_them`; `test_include_nested_keeps_them`; `test_unit_prefix_limits_every_table`; `test_a_refusal_repeated_with_the_same_reason_is_an_immediate_repeat` (two rows, same unit and normalised text, one session); `test_calls_to_recovery_runs_on_door_rows`; `test_default_rows_json_is_identical_to_rows_mcp`; `test_an_empty_door_corpus_exits_1_with_a_message`.
- [ ] **Step 2: Run** the new tests. Expected: FAIL (`unrecognized arguments: --rows`).
- [ ] **Step 3: Implement** the flags and `class_table`; in door mode `main` calls the existing analyses with the door rows, skips the two MCP-only sections, and prints a class table and the session-key note in text mode.
- [ ] **Step 4: Run** `python3 -m pytest tests/test_friction_probe_door.py tests/test_friction_probe.py -q -p no:cacheprovider`. Expected: PASS.
- [ ] **Step 5: Commit**: `feat(probe): friction-probe --rows door: class table, repeat, recovery and runs over box verbs and scripts`.

### Task 3: `--split-at` in door mode

**Files:**
- Modify: `scripts/friction-probe.py` (`compare_split`, a new `split_stats`)
- Test: `tests/test_friction_probe_door.py`, `tests/test_friction_probe.py`

**Interfaces:**
- Produces: `split_stats(b: dict[str, tuple[int,int]], a: dict[str, tuple[int,int]], blend_b: dict, blend_a: dict, cut: str, clean_only: bool) -> dict`, the arithmetic of today's `compare_split` (everything after the two `try` blocks), unchanged in output; `compare_split(db, cut, clean_only, rows="mcp", unit=None, include_nested=False)`.

- [ ] **Step 1: Write the characterization test first** in `tests/test_friction_probe.py`: `test_split_at_json_is_unchanged_by_the_extraction`, with the expected JSON for the existing fixture written from a run of the current code (run it once, paste the result as the literal). It must pass before any change.
- [ ] **Step 2: Extract** `split_stats` from `compare_split` without changing behavior. Run `python3 -m pytest tests/test_friction_probe.py -q -p no:cacheprovider`. Expected: PASS.
- [ ] **Step 3: Write the failing door tests**: `test_door_split_reports_rates_before_and_after_per_unit` (a unit with 40 rows before and 40 after across a cutoff, error counts differ), `test_door_split_excludes_nested_rows_from_both_arms`, `test_door_split_with_one_side_empty_reports_the_error`. Run them. Expected: FAIL.
- [ ] **Step 4: Implement** door mode in `compare_split`: load door rows through `load_rows` for the whole window, split on `called_at` against the cutoff, count `(n, errors)` per unit, build the blend dicts from `codescout_sha` and `session_id` of the same rows, and call `split_stats`. Wire `--split-at` with `--rows door` in `main` and print the same text as today.
- [ ] **Step 5: Run** both test files. Expected: PASS. **Commit**: `feat(probe): friction-probe --split-at --rows door: per-unit before and after, nested rows out; split_stats extracted with a characterization test`.

### Task 4: `--adoption`

**Files:**
- Modify: `scripts/friction-probe.py` (`adoption`, `main`)
- Test: `tests/test_friction_probe_door.py`

**Interfaces:**
- Produces: `adoption(rows, exclude: set[str], since: str | None) -> list[dict]` with keys `unit, calls, sessions, ok, refusal, failure, first, last`, sorted by calls; flags `--adoption`, `--exclude-session ID` (repeatable), `--since 'YYYY-MM-DD HH:MM:SS'` (UTC). It needs `--rows door`.

- [ ] **Step 1: Write the failing tests**: `test_adoption_counts_distinct_conversations_per_unit`; `test_exclude_session_removes_the_builders_rows`; `test_a_unit_used_only_by_an_excluded_session_is_absent` (Review Focus 5); `test_since_is_a_utc_lower_bound`; `test_adoption_without_rows_door_is_refused`.
- [ ] **Step 2: Run.** Expected: FAIL. **Step 3: Implement** `adoption` and the flags; text mode prints one table. **Step 4: Run** both test files. Expected: PASS. **Step 5: Commit**: `feat(probe): friction-probe --adoption: calls, conversations and classes per unit, with --exclude-session and --since`.

### Task 5: Reconcile on the real corpus, document, file Phase 2

**Files:**
- Modify: `docs/PROBES.md` (the question row for `friction-probe.py` and its detail row: the door view and its blind spots)
- Modify: `scripts/friction-probe.py` docstring (the `the rows` bullet no longer says door rows are left out of everything)

- [ ] **Step 1: Reconcile.** Run `python3 scripts/friction-probe.py --rows door --days 3 --json` on `.codescout/usage.db` and the hand SQL of the spec (`tool_name='call:box'`, `called_at >= <the same window>`): the probe's `call:box` units must sum to the SQL row count minus `nested_excluded`, and its refusal plus failure counts must sum to the SQL error count minus the nested errors. Record both sets of numbers in the commit message. A mismatch is a defect in the probe: fix it with a test first.
- [ ] **Step 2: Edit** `docs/PROBES.md` and the docstring. Blind spots to state: the class comes from the exit code in the stored text; `cc_session_id` accuracy on door rows is not measured; a contained sibling call is mislabelled nested; a verb's own output and the steps inside a verb are not seen; the window is the 30-day retention sweep.
- [ ] **Step 3: File four entries** for the operator's decision, topic `door-rows`, each with `codescout box add '{"title":…,"kind":"note","body":…,"fields":{"topics":["door-rows"]}}'`: the exit code in `command_exit` for door rows; an `err_family` for door errors; a parent marker on a nested row; a client label on door rows. Each body names the probe function that derives the value today and what the column would add.
- [ ] **Step 4: Run** `python3 scripts/python-tests.py --lane light`. Expected: exit 0. **Commit** the two files: `docs(probes): friction-probe door view, its blind spots and the reconciliation numbers`.
