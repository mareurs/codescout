# `codescout call` runs server tools Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout call search_by_description '{...}'` prints the tool's whole JSON on stdout, writes one `call:search_by_description` usage row and leaves every other server tool refused.

**Architecture:** The door gets a second family of tools, `SERVER_CALLABLE`, that runs on `cli::tool_ctx::server_tool_ctx` and calls `crate::tools::Tool::call` directly. The input stages of `call_tool` (JSON parse, control-character guard, `--text`, aliases, `workspace` refusal) move into one function that both families share. The usage row reuses `usage::door::record_call`.

**Tech Stack:** Rust, `tokio`, `serde_json`, `clap`; tests with `tempfile` and `TestToolContextBuilder`.

**Spec:** `docs/superpowers/specs/2026-12-14-call-runs-server-tools-design.md`

## Global Constraints

- One JSON value on stdout; exit 0 on success; `{"ok":false,"error":…}` and exit 1 on failure (the door's contract today).
- The answer is the tool's result as returned, with no `@tool_*` handle and no `_guide` or teach key.
- Only read tools join `SERVER_CALLABLE`. A write tool stays refused: the write gate (`check_tool_access`) runs in the server dispatcher, which the door does not use.
- The usage row is named `call:<tool>` (`usage::door::door_tool_name`).
- Every text of this repository is English.
- Write files with absolute paths under `/home/marius/work/claude/codescout/.worktrees/call-server-tools/`: a relative path in `edit_file` or `create_file` writes to the main checkout (open friction `2026-12-14-edit-file-with-a-relative-path-writes-to-the-main-checkout`). Check `abs_path` in each answer.
- Test in the worktree with `scripts/with-slot.sh cargo test --lib cli::call` and `scripts/with-slot.sh cargo test --test cli_call`. Run the gate only at integration (Task 5).
- Commit by path: `git -C <worktree> add -- <file> && git -C <worktree> commit -m "<msg>" -- <file>`.

## Review Focus

- A result over about 9 KB comes back whole, with no `output_id`: Task 3 (`a_large_answer_is_printed_whole`).
- A project that was never indexed: the door prints the tool's own answer or refusal, never "not callable": Task 3.
- `--project <dir>` picks both the context and the project of the usage row: Task 3.
- A write or unknown tool (`edit_code`, `run_command`, `no_such_tool`) stays refused, builds no context and writes no row: Task 2.
- Invalid JSON, a `\t` decoded from an escape, and a `workspace` key are refused and recorded for the second family as for `doc`: Task 3.

---

### Task 1: Share the input stages and decouple `CallRecord` from the librarian context

No behaviour change. The existing tests stay green.

**Files:**
- Modify: `src/cli/call.rs`

**Interfaces:**
- Produces: `CallRecord::for_project(project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>, tool: &'a str) -> Self`. `start` and `start_with` keep their signatures and fill `project` from `ctx.current_project.clone()`. The struct holds `project` in place of `ctx`; `write` reads `self.project`.
- Produces: `fn prepare_input(record: &CallRecord<'_>, tool: &str, raw_input: &str, texts: &[TextArg], encoded: bool, stdin: &mut dyn std::io::Read, aliases: crate::tools::param_alias::AliasMap) -> Result<(Value, Vec<String>), Outcome>`. `Ok` holds the input object and the `filled` field list. `Err` is the answer the door prints now: a recorded refusal, or the `json_help` answer.

- [ ] **Step 1: Run the door's tests to get the baseline.** Run `scripts/with-slot.sh cargo test --lib cli::call` and `scripts/with-slot.sh cargo test --test cli_call`. Expected: PASS. Note the counts.
- [ ] **Step 2: Change `CallRecord` to hold `project`.** `CallRecord.ctx` is read only in `write` (`src/cli/call.rs:196`, verified by grep). Add `for_project` and make `start_with` call it.
- [ ] **Step 3: Extract `prepare_input` from `call_tool`.** It takes the stages from "parse the input" to "refuse a `workspace` key", in their present order and with their present refusal texts. `call_tool` passes `librarian_param_aliases(tool)` and then calls `registered_tool`.
- [ ] **Step 4: Run both test commands.** Expected: the same counts, all PASS.
- [ ] **Step 5: Commit** `src/cli/call.rs` with the message `refactor(cli): call_tool shares its input stages and CallRecord holds the project`.

### Task 2: The second registry, the refusal and the schema

**Files:**
- Modify: `src/cli/call.rs`
- Test: `src/cli/call.rs` (module `server_family_tests`)

**Interfaces:**
- Produces: `pub const SERVER_CALLABLE: &[&str] = &["search_by_description"];`
- Produces: `fn server_tool(tool: &str) -> Option<std::sync::Arc<dyn crate::tools::Tool>>`, a `match` with one arm per name (`Arc::new(crate::tools::SemanticSearch)`; use the path `src/server.rs` imports it by). The server keeps its tool list inline in `from_parts_with_env`, so there is no registry to search.
- Produces: `fn is_callable(tool: &str) -> bool` over both lists. `refuse_uncallable` uses it, and its message lists the names of both lists joined by `, ` in one sentence.
- `schema_outcome` and `help_outcome` answer for a server tool from `t.input_schema()`; `super::call_help::render` takes the schema as it does for `doc`.

- [ ] **Step 1: Write the failing tests** in `server_family_tests`:
  - `every_server_callable_name_resolves`: for each `name` in `SERVER_CALLABLE`, `server_tool(name).unwrap().name() == name`.
  - `the_refusal_lists_both_families`: `refuse_uncallable("edit_code")` is `Some`, and its `stdout` contains `doc`, `librarian` and `search_by_description`.
  - `a_write_tool_is_refused_before_a_context_or_a_row_exists`: for `edit_code`, `run_command`, `no_such_tool`, `outcome_of` with `project` set to a fixture with a `usage.db` (copy `project_with_usage_db` from `uncallable_tool_tests`) has `code == 1` and the table `tool_calls` still has 0 rows.
  - `the_schema_and_help_of_a_server_tool_are_answered`: `schema_outcome("search_by_description")` has `code == 0` and its `stdout` parses to a JSON object whose `properties` hold `query`; `help_outcome("search_by_description", None).code == 0`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::call::server_family_tests`. Expected: FAIL (the names do not exist).
- [ ] **Step 3: Implement** `SERVER_CALLABLE`, `server_tool`, `is_callable`, and the two outcome branches. `CALLABLE_TOOLS` and the check in `run_recorded_in` stay as they are: they guard the librarian family.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `src/cli/call.rs`: `feat(cli): codescout call knows a second family of tools`.

### Task 3: Run a server tool through the door

**Files:**
- Modify: `src/cli/call.rs`
- Test: `src/cli/call.rs` (module `server_family_tests`)

**Interfaces:**
- Consumes: `prepare_input`, `CallRecord::for_project`, `server_tool`, `crate::cli::tool_ctx::server_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext>`.
- Produces: `pub(crate) async fn call_server_tool(tool: &dyn crate::tools::Tool, ctx: &crate::tools::ToolContext, project: Option<std::sync::Arc<CurrentProject>>, raw_input: &str, texts: &[TextArg], encoded: bool, stdin: &mut dyn std::io::Read) -> Outcome`. It runs `prepare_input`, applies the aliases the MCP dispatcher applies to this tool, calls `tool.call(input, ctx)`, writes the row with `record.write`, and ends with `outcome_of_result`. It takes no write lock and adds no guide.
- `outcome_inner` calls `server_tool(&args.tool)` after `refuse_uncallable` and before `open_ctx`. It resolves the project root as `open_ctx` does (`--project`, else the repository root at or above the cwd; reuse `current_project_for` or `lookup_git_root`), builds the context with `server_tool_ctx`, and builds the `CurrentProject` for the row.

- [ ] **Step 1: Find the dispatcher's aliases.** Run `grep -n "normalize_params" src/server.rs src/tools/param_alias.rs`. Use the alias map the server applies to `search_by_description`. If it has none, pass an empty map and say so in the commit message.
- [ ] **Step 2: Write the failing tests.** Use a stub `impl crate::tools::Tool` in the test module for the first two, and the real tool for the rest.
  - `a_large_answer_is_printed_whole`: the stub returns `json!({"blob": "x".repeat(50_000)})`. `call_server_tool` returns `code == 0`, `stdout` parses to that value, and `stdout` has no `output_id`.
  - `a_server_call_writes_one_row_named_after_the_tool`: with the stub named `search_by_description`, the fixture's `tool_calls` holds one row with `tool_name == "call:search_by_description"`.
  - `a_never_indexed_project_gets_the_tools_own_answer`: `outcome_of` with `tool: "search_by_description"`, `input: {"query":"anything"}` and `project` set to a fixture with no index gives a `stdout` that parses as JSON and does not contain "not callable" or "not a registered tool"; one row exists whatever the exit code is.
  - `project_flag_picks_the_project_of_the_row`: two fixtures A and B; a call with `project = A` adds a row to A and none to B.
  - `a_bad_input_is_refused_and_recorded_for_a_server_tool`: invalid JSON, the JSON text `{"query":"C:\temp"}` (the `\t` decodes to a TAB) and `{"query":"x","workspace":"/tmp"}` each give `code == 1` and one added row.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib cli::call::server_family_tests`. Expected: FAIL.
- [ ] **Step 4: Implement** `call_server_tool` and the `outcome_inner` branch. Add one case to `tests/cli_call.rs` that runs the built binary: `codescout call search_by_description --schema` exits 0 and prints JSON.
- [ ] **Step 5: Run** both test commands from the Global Constraints. Expected: PASS.
- [ ] **Step 6: Measure** on this project (it has an index): `codescout call search_by_description '{"query":"door records usage"}'`, 3 runs, wall time. Write the numbers in the commit body. If a run is over 2 s, stop and report: `Agent::new` and `LspManager` in a one-shot process then need their own design.
- [ ] **Step 7: Commit** `src/cli/call.rs` and `tests/cli_call.rs`: `feat(cli): codescout call runs search_by_description on the server context`.

### Task 4: Documents and readers that state the callable list

**Files:**
- Modify: files that `grep` finds, and only those that state the list.

- [ ] **Step 1: Find them.** Run `grep -rn "callable tools\|CALLABLE_TOOLS\|doc, librarian\|doc and librarian" src docs/superpowers bundled scripts .codescout/system-prompt.md --include=* -l`. Read `src/prompts/README.md` for the rule that a behaviour change updates the prompt surfaces in the same change.
- [ ] **Step 2: Update each text that says the door runs only `doc` and `librarian`.** State the current situation only, with no history. A plan or spec that records a past decision stays as it is.
- [ ] **Step 3: Check the readers of `usage.db`.** Run `grep -rn "call:doc\|call:librarian" src scripts bundled`. A reader that lists those two names and not the prefix `call:` must take the new row; fix it and add a test where the reader has one.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib prompts` and the tests of any reader you changed. Expected: PASS.
- [ ] **Step 5: Commit** the changed files by path: `docs(cli): the door's callable list names search_by_description`.

### Task 5: Integrate

- [ ] **Step 1: Run the gate** once, in the worktree: `./scripts/gate.sh`. Expected: it ends green. On a failure, fix it in the task that owns the code.
- [ ] **Step 2: Review.** Dispatch one reviewer on the most capable model for the whole branch. Its brief tells it to load `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion` itself, and names the spec and this plan.
- [ ] **Step 3: Merge** `feat/call-server-tools` into `experiments` by the commit sequence in `docs/conventions/shared-checkout-commit-sequence.md`. Do not push.
- [ ] **Step 4: Build and tell.** Run `./scripts/rb.sh`, then `/mcp`. Post one notice to the repository: the door runs `search_by_description`, prints the whole JSON, and sessions that call it through JSON-RPC (kat:3386633, `scripts/evals/measures/semantic-search`) can drop the envelope branch. Name the commit.
- [ ] **Step 5: Close the loop.** Add the commit to the friction `2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an` with `codescout box quality/frictions edit`.
