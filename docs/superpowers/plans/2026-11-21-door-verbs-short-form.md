# The Short Form of the Common Doc Work Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout doc get|find|create|update` run the same code as `codescout call doc`, so they record usage, add the guide, stamp the audit verb and take the write lock once, and an agent gets JSON without a flag.

**Architecture:** `src/cli/call.rs` gets one function, `run_recorded`, that holds the tail of `call_tool` (tool lookup, aliases, write lock, run, usage row, guide). The four verbs of `src/cli/doc.rs` build their MCP argument object as they do today, add `"action"`, and call it. The shell gate and the companion hook learn the two hazards for `codescout doc create|update`.

**Tech Stack:** Rust (clap, serde_json, tokio), the `usage.db` recorder (`crate::usage::door::record_call`), Python (`measure-usage.py`), Node (the companion hook).

**Spec:** `docs/superpowers/specs/2026-11-21-door-verbs-short-form-design.md` (approved 2026-11-21). Direction entry `ca4252690040e892`, point 5.

## Global Constraints

- Scope is `get`, `find`, `create`, `update`. The other verbs (`move`, `link`, `graph`, `state-at`, `event`, `augment`, `refresh`) and every flag name stay as they are.
- The usage row is `call:doc`. Its `_door` object gains `"via":"doc-verb"`. `_door.text` is `[]` and `_door.encoded` is `false` for a verb call (the values come from Rust, no guard runs).
- Output is JSON when `--json` is given or stdout is not a terminal; the table when stdout is a terminal. JSON is the pretty JSON that `--json` prints today. The `_guide` text stays inside the JSON; in table mode it prints after the table.
- A machine caller that passes `--json` sees no change (`tests/cli_doc.rs`, `tests/cli_write_lock.rs`, `tests/cli_doc_audit_verb.rs` stay green unchanged unless a task says otherwise).
- A write takes the write lock once. A failed verb exits non-zero with its error on stderr, as today.
- Agent-facing prompt text states the current situation only, with no history (`src/prompts/README.md`).
- Commit own finished work at once, by pathspec (`git commit -m "…" -- <paths>`); never push; stage by name. Gate: `./scripts/gate.sh --check` before the last task closes. Work in a worktree under `.worktrees/` (`superpowers:using-git-worktrees`).

## Review Focus

Each line is pinned by a test in the task named after it.

1. A markdown body with a backtick, `$`, CRLF and no final newline passes `--body -` byte for byte (Task 2).
2. `--project <dir>` run from another directory writes its usage row into that project's `usage.db`, not the cwd's (Task 2).
3. A failing verb (`get` of an unknown id) exits non-zero, prints nothing on stdout, and leaves a failed `call:doc` row (Task 2).
4. With `CLAUDE_CODE_SESSION_ID` set, the first short-form call carries `_guide` in its JSON and the second does not (Task 2).
5. A caller that read the table of `doc get` from a pipe now reads JSON; the manual says so (Task 5).

---

### Task 1: One recorded path for the door and the verbs

**Files:**
- Modify: `src/cli/call.rs` (`annotated`, `call_tool`, new `run_recorded`)
- Test: unit tests in `src/cli/call.rs` (`mod tests`); `tests/cli_call.rs` stays green

**Interfaces:**
- Produces: `pub(crate) async fn run_recorded(ctx: &ToolContext, tool: &str, input: Value, via: &'static str) -> anyhow::Result<Value>`. It finds the tool in `all_tools()` (error: `` `{tool}` is not a registered tool ``), applies `normalize_params`, runs `run_tool` (which takes the write lock for a write), writes the usage row with `annotated(.., Some(via))`, and returns the tool's `Value` with the guide attached by `attach_door_guide`. A tool error is returned as `Err` after the row is written.
- Produces: `fn annotated(input: &Value, text: &[String], encoded: bool, via: Option<&str>) -> Value`. `_door` is present when `text` is non-empty, `encoded` is true or `via` is `Some`; it holds `text`, `encoded` and, when given, `via`.

- [ ] **Step 1: Write the failing unit tests** in `src/cli/call.rs`:
  - `annotated_marks_the_form_of_a_verb_call`: `annotated(&json!({"action":"get","id":"x"}), &[], false, Some("doc-verb"))["_door"] == json!({"text":[],"encoded":false,"via":"doc-verb"})`.
  - `annotated_without_text_encoded_or_via_adds_no_door_key`: same input, `None` → no `_door` key.
  - `annotated_keeps_text_and_encoded_when_there_is_no_via`: `&["/body".into()], true, None` → `_door == {"text":["/body"],"encoded":true}` (no `via` key).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib annotated_ -- --nocapture`. Expected: FAIL (the new parameter does not exist).
- [ ] **Step 3: Implement** the new `annotated` parameter and `run_recorded`. `call_tool` and `run_recorded` share one private function for the tail, so the row and the guide logic exist once. Update every caller of `annotated`.
- [ ] **Step 4: Run** the three unit tests and `scripts/with-slot.sh cargo test --test cli_call`. Expected: PASS (the door's behaviour is unchanged).
- [ ] **Step 5: Commit** `src/cli/call.rs` by pathspec: `refactor(door): one recorded path for the door and the doc verbs; the usage row can name the form that made the call`.

### Task 2: The four verbs run through it, JSON when piped

**Files:**
- Modify: `src/cli/doc.rs` (`run_get`, `run_find`, `run_create`, `run_update`; remove `create_call` and `update_call`), `src/cli/mod.rs` (an output rule next to `CommonOpts::output`)
- Test: unit tests in `src/cli/doc.rs`; integration tests in `tests/cli_call.rs` (reuse `fixture`, `codescout`, `door`, `printed`, `create_spec` and its recorded-row reader); `tests/cli_doc.rs`, `tests/cli_write_lock.rs`, `tests/cli_doc_audit_verb.rs` stay green

**Interfaces:**
- Consumes: `run_recorded` (Task 1); `build_create_tool_args(&CreateArgs) -> Result<Value>` and `build_update_tool_args(&UpdateArgs) -> Result<Value>` (exist, return the object without `action`).
- Produces: `fn build_get_tool_args(args: &GetArgs) -> Value` and `fn build_find_tool_args(args: &FindArgs) -> Result<Value>` (the translation now inside `run_get` and `run_find`, same keys, no `action`).
- Produces: `async fn through_the_door(ctx: &ToolContext, action: &str, tool_args: Value) -> Result<Value>` (inserts `"action"`, calls `run_recorded(ctx, "doc", input, "doc-verb")`).
- Produces: `pub fn short_form_json(json_flag: bool, stdout_is_terminal: bool) -> bool` in `src/cli/mod.rs`, and `fn write_short_form<W: std::io::Write>(v: Value, json: bool, no_color: bool, w: &mut W) -> Result<()>` in `src/cli/doc.rs` (JSON keeps `_guide`; the table path removes `_guide` before `format::write_value` and writes it after a blank line).

- [ ] **Step 1: Write the failing tests.**
  - Unit: `short_form_json_table` over `(false,false)→true`, `(false,true)→false`, `(true,true)→true`, `(true,false)→true`. `build_get_tool_args_carries_every_flag` and `build_find_tool_args_matches_the_old_translation` (same keys as the current bodies of `run_get` and `run_find`; no `action`). `write_short_form_prints_the_guide_after_the_table` (table mode: output ends with the guide text and holds no `_guide` key text before it) and `write_short_form_json_keeps_the_guide_in_the_object`.
  - Integration, in `tests/cli_call.rs`, no `CLAUDE_CODE_SESSION_ID` unless stated:
    - `short_form_get_equals_the_door_answer` and `short_form_find_equals_the_door_answer`: `codescout doc get <id> --project <dir>` (no `--json`, stdout is a pipe) parses as JSON equal to the door's answer for the same input; `doc find --kind spec` likewise.
    - `short_form_body_from_stdin_keeps_the_bytes` (Review Focus 1): `doc create --kind spec --title t --rel-path docs/b.md --body -` with stdin ``"a `b` $c\r\nend"``, then `doc update <id> --body -` with a second such body; the door's `get` with `full` returns each body as written plus the single newline the store adds (assert the exact string).
    - `short_form_rows_name_their_form`: after `get`, `find`, `create`, `update`, the fixture's `usage.db` holds four `call:doc` rows, each with `_door.via == "doc-verb"`, `_door.text == []`, `_door.encoded == false`, outcome `success`.
    - `short_form_row_lands_in_the_named_project` (Review Focus 2): run with cwd = another temp dir and `--project <fixture dir>`; the row is in the fixture's `usage.db`.
    - `short_form_failure_leaves_a_failed_row` (Review Focus 3): `doc get nosuchid` exits non-zero, stdout empty, stderr non-empty, one `call:doc` row with outcome not `success`.
    - `short_form_first_call_carries_the_guide` (Review Focus 4): with `CLAUDE_CODE_SESSION_ID=s1`, the first `doc get` JSON has a `_guide` string and the second does not (mirror `a_session_id_adds_the_guide_to_the_first_call_of_a_shape_only`).
    - `short_form_create_stamps_doc_create`: after `doc create`, the audit row's `verb` is `doc.create` (the assertion style of `tests/cli_doc_audit_verb.rs`).
- [ ] **Step 2: Run** the new tests. Expected: FAIL (no rows, no `via`, table on a pipe).
- [ ] **Step 3: Implement** the builders, `through_the_door`, `short_form_json`, `write_short_form`; switch the four `run_*` functions to them. `run_find` keeps its `semantic_search_needs_an_embedder` check before it opens the context. `run_create` and `run_update` drop their own `write_lock::take` (`run_tool` takes it) and `create_call` and `update_call`; rewrite the unit tests in `src/cli/doc.rs` that pinned those two seams so that they assert the stamp through `through_the_door` against the in-memory catalog (`move_call` and `link_call` keep their seams and tests). `get` and `find` take `--json` or a pipe as `short_form_json` says.
- [ ] **Step 4: Run** the new tests, then `scripts/with-slot.sh cargo test --test cli_doc --test cli_write_lock --test cli_doc_audit_verb --test cli_call`. Expected: PASS, with no edit to those four files other than `tests/cli_call.rs`.
- [ ] **Step 5: Commit** the changed `src/` and test files by pathspec: `feat(doc): get, find, create and update run through the door's recorded path; JSON when stdout is not a terminal`.

### Task 3: The shell gate judges `codescout doc create|update`

**Files:**
- Modify: `src/util/path_security.rs` (`door_shell_hazard`, `DoorShellHazard`), `src/tools/run_command/inner.rs` (step 2.6b message and hint)
- Test: `door_shell_hazard_table` in `src/util/path_security.rs`; `src/tools/run_command/tests.rs`

**Interfaces:**
- Produces: `DoorShellHazard::DoubleQuotedBody { excerpt: String }`: a double-quoted word that directly follows `--body` (`--body "…"` or `--body="…"`) in a `codescout doc create|update` command and holds an unescaped backtick or `$`; `excerpt` is the first 40 characters of the word.
- The invocation pattern also matches `codescout doc create` and `codescout doc update` (with or without a path prefix, at an unquoted position). `codescout doc get|find|…` is not examined. An unquoted heredoc is refused for the new invocations too.

- [ ] **Step 1: Write the failing rows** in `door_shell_hazard_table` (the variant pinned, as the table does today):
  - ``codescout doc create --kind spec --title t --rel-path docs/x.md --body - <<'EOF'\nb `x` $y\nEOF`` → `None`
  - the same with `<<EOF` → `UnquotedHeredoc { delimiter: "EOF" }`
  - ``codescout doc update ID --body "run `ls`"`` → `DoubleQuotedBody`
  - `codescout doc update ID --body="$HOME"` → `DoubleQuotedBody`
  - ``codescout doc update ID --body 'run `ls`'`` → `None`
  - `codescout doc update ID --title "$X" --body -` → `None`
  - ``codescout doc get ID --heading "## A `x`"`` → `None`; ``codescout doc find --semantic "a `b`"`` → `None`
  - `echo "run codescout doc create"` → `None`
  In `src/tools/run_command/tests.rs`: a `run_command` of the unquoted-heredoc `doc update` command is refused and its hint names `--body -` and a quoted delimiter; `acknowledge_risk=true` lets it through to the executor check (same style as the existing door-gate tests).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib door_shell_hazard`. Expected: FAIL.
- [ ] **Step 3: Implement** the pattern, the variant and the scan in `door_shell_hazard`, and the new `match` arm and hint text in `inner.rs`. The doc comment of `door_shell_hazard` names `codescout doc create|update` and the new check.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib door_shell_hazard` and the `run_command` door tests. Expected: PASS.
- [ ] **Step 5: Commit** both source files and the test file by pathspec: `feat(run_command): the door gate judges codescout doc create|update: an unquoted heredoc and a double-quoted --body that holds a backtick or $`.

### Task 4: The companion hook says the same

**Files (repository `/home/marius/work/claude/claude-plugins/codescout-companion`, not the worktree):**
- Modify: `hooks/door-shell-guard.mjs`
- Test: `hooks/door-shell-guard.test.sh`

**Interfaces:**
- Consumes: the rules of Task 3. The deny text still ends "use run_command with acknowledge_risk=true".

- [ ] **Step 1: Add the rows of Task 3's table** to `hooks/door-shell-guard.test.sh` (a deny for the unquoted heredoc and the two double-quoted `--body` forms; allow for the rest). Run `bash hooks/door-shell-guard.test.sh`. Expected: the new deny rows FAIL.
- [ ] **Step 2: Implement** the same two rules for `codescout doc create|update` in the hook.
- [ ] **Step 3: Run** the test script. Expected: PASS (the 29 earlier tests and the new ones).
- [ ] **Step 4: Commit** the two files by pathspec in that repository: `feat(door-shell-guard): judge codescout doc create|update like call and box`. Do not push. Never stage the peer's uncommitted change to `.gitignore`.

### Task 5: Teaching, measurement, manual

**Files:**
- Modify: `.codescout/system-prompt.md` (the door line), `docs/manual/src/concepts/artifact-cli.md`, `.codescout/scripts/residuals/measure-usage.py`
- Test: `tests/test_box_residuals_measure_usage.py`; the prompt-surface tests named in `src/prompts/README.md`

**Interfaces:**
- Produces: in `measure`'s result, `door_input` gains `short_form_calls` and `short_form_failed` (rows with `$._door.via = 'doc-verb'`, and of those with `outcome != 'success'`). `render` prints, with the other door lines, `- by the short form (`codescout doc get|find|create|update`): N (M failed)`.

- [ ] **Step 1: Write the failing tests** in `tests/test_box_residuals_measure_usage.py`: the counts for a database with two `doc-verb` rows (one failed) and one plain door row; the rendered line; a window with door calls and none from a verb prints `0 (0 failed)`; the existing four door-input tests stay green. Run `python3 -m pytest tests/test_box_residuals_measure_usage.py -q`. Expected: the new tests FAIL.
- [ ] **Step 2: Implement** the two counts and the render line in `measure-usage.py`.
- [ ] **Step 3: Edit the teaching.** The door line of `.codescout/system-prompt.md` names the four short forms with one example each (`codescout doc get <id> --heading "## A"`; `codescout doc find --kind … --semantic …`; `create … --body -` with a quoted heredoc; `update <id> --body -`) and keeps the JSON form for every other action. `artifact-cli.md` says that the four verbs print JSON when stdout is not a terminal, that `--json` forces it, and that they run through the same path as `codescout call doc` (usage rows, guide). Read `src/prompts/README.md` and bump what it says an edit to this surface needs; keep the scripting guide within its cap (2150 bytes).
- [ ] **Step 4: Run** `python3 -m pytest tests/test_box_residuals_measure_usage.py -q`, then the prompt-surface tests, then `./scripts/gate.sh --check`. Expected: PASS; if the gate is red only on `result_caps::every_cap_constant_is_classified` for `tee.rs` and `door.rs` constants that this branch did not touch, report it and do not fix it here.
- [ ] **Step 5: Commit** the five files by pathspec: `docs(door): the system prompt teaches the four short forms; measure-usage counts them apart; the manual names the output rule`.
