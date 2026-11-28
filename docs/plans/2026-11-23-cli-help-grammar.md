---
id: '6c469ec21c8dbd72'
kind: plan
status: draft
title: CLI help grammar implementation plan
---

# CLI Help Grammar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout <path> help [<name>]` and `codescout <path> [<name>] --help` give the same help on every command, and `codescout call doc help [<action>]` lists the `doc` actions and one action's parameters.

**Architecture:** A pure argv rewrite in `src/cli/help_grammar.rs` turns a final `help` into `--help` on clap leaf commands that did not disable their help flag; `main.rs` applies it before parsing. The `call` door answers a bare `help` input (and `{"action":"help"}`) with a text help built from the callable schema by a new label parser in `librarian::tools`. Every refusal of the door carries a `see` key added at one chokepoint.

**Tech Stack:** Rust, clap 4.6 builder API (`find_subcommand`, `is_disable_help_flag_set`, `get_arguments`, `Arg::get_long/get_short/get_action().takes_values()`), serde_json.

**Spec:** `docs/specs/2026-11-23-cli-help-grammar-design.md` ([[2026-11-23-cli-help-grammar-design]]). Session log: `docs/trackers/cli-help-grammar-session-log.md` (F-1, F-2).

## Global Constraints

- No `help` action in the `doc` tool schema; `src/librarian/advertised.rs` and its "9 of 18" stay unchanged; `strip_label` keeps its first-label contract (F-2).
- The `box` parser is not touched; `codescout box help` keeps printing the core card.
- Required parameters are not marked in the help (F-1); the per-action help says so in one line.
- A tool's own `hint` in a refusal is never overwritten; `see` is a separate key.
- Tests: `scripts/with-slot.sh cargo test --lib --no-default-features <filter>` per task; `./scripts/gate.sh` once at the end.
- Commit each task with a pathspec commit (`git commit -- <paths>`), message citing the spec id.

## Review Focus

1. `codescout hot-view help` when a collection really is named `help`: `codescout hot-view -- help` must still reach `hot-view` with `help` as the collection (Task 1 test `double_dash_keeps_help_as_a_value`).
2. `codescout index --project help` (a value-taking option right before `help`): no rewrite, clap reads `help` as the path (Task 1 test `a_value_of_an_option_is_not_rewritten`).
3. `codescout call doc help create` must list `kind`, `title` and `body` although their descriptions open with a `find:` or `create:` label first (F-2; Task 2 test `every_label_segment_counts`).
4. `codescout call doc help` run outside any project (no `.codescout/`, no git root): exit 0, like `--schema` (Task 3 test `help_needs_no_project`).
5. A failed `call` whose tool error already has a `hint`: both `hint` and `see` present, `hint` unchanged (Task 4 test `see_never_replaces_the_tool_hint`).

---

### Task 1: Trailing `help` rewrite for leaf commands

**Files:**
- Create: `src/cli/help_grammar.rs`
- Modify: `src/cli/mod.rs` (add `pub mod help_grammar;`), `src/main.rs:507` (`let cli = Cli::parse();`)

**Interfaces:**
- Produces: `pub fn rewrite_trailing_help(root: &clap::Command, args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString>`. `args[0]` is the binary name. Returns `args` unchanged unless every rule below holds; then the last element becomes `--help`.

Rules, in order: walk `args[1..]` with `find_subcommand`, skipping tokens that start with `-` (and the value of an option that takes one), until a token is not a subcommand; the command reached must have no subcommands and `!is_disable_help_flag_set()`; the last token is exactly `help`; no `--` token appears between the leaf's name and `help`; the token before `help` is not an option of the leaf whose action `takes_values()` and that has no `=`.

- [ ] **Step 1: Write the failing tests** in `src/cli/help_grammar.rs` `#[cfg(test)] mod tests`, over a hand-built command: root `t` with subcommands `leaf` (positional `key`, option `--project <P>`, flag `--json`), `group` (subcommand `inner`), `own` (`disable_help_flag(true)`, positional `key`).
  - `leaf_help_becomes_flag`: `t leaf help` → `t leaf --help`
  - `leaf_after_flags_help_becomes_flag`: `t leaf --json help` → `t leaf --json --help`
  - `group_is_left_to_clap`: `t group help` unchanged; `t help leaf` unchanged
  - `own_help_command_is_exempt`: `t own help` unchanged
  - `help_not_last_is_unchanged`: `t leaf help x` unchanged
  - `double_dash_keeps_help_as_a_value`: `t leaf -- help` unchanged
  - `a_value_of_an_option_is_not_rewritten`: `t leaf --project help` unchanged; `t leaf --project=. help` → `t leaf --project=. --help`
  - `root_alone_is_unchanged`: `t help` and `t` unchanged
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib --no-default-features help_grammar` — expect compile error (function missing).
- [ ] **Step 3: Implement** `rewrite_trailing_help` per the rules above. Add `pub mod help_grammar;` to `src/cli/mod.rs`.
- [ ] **Step 4: Run** the same filter — expect 8 passed.
- [ ] **Step 5: Wire it** in `src/main.rs`: replace `Cli::parse()` with `Cli::parse_from(codescout::cli::help_grammar::rewrite_trailing_help(&Cli::command(), std::env::args_os().collect()))`. Add a `#[cfg(test)]` test in `main.rs` named `real_cli_rewrites_leaves_and_spares_box` asserting on `Cli::command()`: `codescout index help` → `--help`; `codescout hot-view help` → `--help`; `codescout call help` → `--help`; `codescout box help` unchanged; `codescout box frictions help note` unchanged; `codescout doc help find` unchanged.
- [ ] **Step 6: Verify by hand** (after `cargo build`): `target/.../codescout index help` exits 0 and prints the `index` help; `codescout box help` prints the core card as before.
- [ ] **Step 7: Commit** `feat(cli): a final help on a leaf command prints its help (spec c60eb46a0dad14a6)`.

### Task 2: Label parser for the `doc` schema

**Files:**
- Modify: `src/librarian/tools/mod.rs` (next to `unknown_action_error`)

**Interfaces:**
- Produces: `pub(crate) fn label_actions(description: &str, actions: &[&str]) -> Vec<String>` — every action named by a label segment of `description`, in first-seen order, no duplicates. A segment is `name(/name)*:` followed by whitespace, at the start of the text or after `. ` or `; `, and counts only when every token is in `actions`.

- [ ] **Step 1: Write the failing tests** (`#[cfg(test)]` in the same file or its existing test module):
  - `every_label_segment_counts`: `"find: shortcut eq-filter on kind. create: artifact kind (spec/plan)"` with actions `[find, create]` → `["find", "create"]`
  - `a_slash_label_names_each_action`: `"find: x. create/update: y"` → `["find", "create", "update"]`
  - `a_word_that_is_not_an_action_is_not_a_label`: `"Note: see find"` → `[]`; `"Operation to perform. get = read"` → `[]`
  - `every_doc_property_but_action_is_labelled`: over `Artifact.input_schema()`, each property except `action` yields at least one action; `kind`, `title` and `body` include `create` (pins F-2's measurement).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib --no-default-features label_` — expect compile error.
- [ ] **Step 3: Implement** `label_actions` (the `regex` crate is already a dependency; a hand scan is also fine).
- [ ] **Step 4: Run** the filter — expect 4 passed.
- [ ] **Step 5: Commit** `feat(librarian): label_actions reads every action label of a schema description (spec c60eb46a0dad14a6, F-2)`.

### Task 3: `codescout call <tool> help [<action>]`

**Files:**
- Create: `src/cli/call_help.rs` (declare `mod call_help;` in `src/cli/mod.rs`)
- Modify: `src/cli/call.rs` — `CallArgs` (new positional), `outcome_of` (route before `refuse_uncallable`'s input path, after `--schema`), `call_tool` (route `{"action":"help"}` after the object check)

**Interfaces:**
- Consumes: `label_actions` (Task 2); `all_tools()` and `refuse_uncallable` (`call.rs`), as `schema_outcome` uses them.
- Produces: `pub(crate) fn help_outcome(tool: &str, action: Option<&str>) -> Outcome` in `call_help.rs` (`Outcome` and its fields become `pub(crate)` if they are not). `CallArgs` gains `#[arg(value_name = "ACTION")] pub topic: Option<String>` documented "read only after `help`: the action to explain".

Output (plain text, not JSON):
- `help_outcome(tool, None)`: exit 0. First line `codescout call <tool>: <N> actions. codescout call <tool> help <action> lists one action's parameters.`; then one line per action of the `action` enum, `  <action>  <param>, <param>, ...` (its labelled parameters, schema order).
- `help_outcome(tool, Some(a))`, `a` in the enum: exit 0. First line `<a>: parameters (required ones are not marked: the schema has no per-action required list)`; then per labelled parameter `  <name> (<type>)[ one of: <enum values>]: <description>`.
- Unknown `a`: exit 2, `unknown action '<a>' — expected one of: <enum>`.
- Uncallable tool: the existing `refuse_uncallable` outcome.
- In `outcome_of`: `input == Some("help")` → `help_outcome(&args.tool, args.topic.as_deref())`, before any project is opened. A `topic` with any other input → failure `a third argument is read only after help`.
- In `call_tool`: an object whose `action` is `"help"` → `help_outcome(tool, input["topic"].as_str())`, unrecorded.

- [ ] **Step 1: Write the failing tests** in `call_help.rs`:
  - `lists_every_action_with_its_parameters`: stdout has 18 action lines and the `create` line contains `kind`, `title`, `body`, `rel_path`.
  - `one_action_lists_its_parameters_with_enum_values`: `help_outcome("doc", Some("get"))` contains `id (string)` and `links_direction` with `one of:`.
  - `unknown_action_exits_2_and_lists_the_actions`: code 2, stdout contains `expected one of: find, get`.
  - `help_needs_no_project`: `outcome_of(&CallArgs{tool:"doc", input:Some("help"), topic:None, project:Some(<empty tempdir>), ..})` → code 0.
  - `json_help_action_gets_the_same_text`: via `call_tool` with input `{"action":"help","topic":"get"}` equals `help_outcome("doc", Some("get")).stdout` (fixture: `uncallable_tool_tests::project_with_usage_db`).
  - `a_topic_after_json_input_is_refused`: `topic: Some("get")` with input `{"action":"find"}` → code 1, error names `help`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib --no-default-features call_help` — expect compile error.
- [ ] **Step 3: Implement** `help_outcome`, the `topic` field, and the two routes.
- [ ] **Step 4: Run** `call_help` and the existing `cli::call` tests — all pass.
- [ ] **Step 5: Verify by hand**: `codescout call doc help`, `codescout call doc help create`, `codescout call doc help nope` (exit 2), `codescout call help` (prints `call --help`, from Task 1).
- [ ] **Step 6: Commit** `feat(call): codescout call <tool> help [<action>] lists actions and one action's parameters (spec c60eb46a0dad14a6)`.

### Task 4: `see` key on every refusal of the door

**Files:**
- Modify: `src/cli/call.rs` — `outcome_of`

**Interfaces:**
- Produces: `fn with_see(out: Outcome, tool: &str, action: Option<&str>) -> Outcome` — when `out.code != 0` and `out.stdout` parses as a JSON object without `see`, inserts `"see": "codescout call <tool> help"` (plus ` <action>` when `action` is an action of the tool's enum; for an uncallable tool `"codescout call --help"`). Anything else is returned unchanged (help text, success, non-object).
- `outcome_of` applies it once to every outcome it returns after the `--schema` branch; `action` is read from the input object when the input text parses (inline, `@file` or stdin text after it is read), else `None`.

- [ ] **Step 1: Write the failing tests** (pure, on `with_see`):
  - `a_refusal_gets_see_with_the_action`: failure for input action `update` → `see == "codescout call doc help update"`.
  - `an_unknown_action_gets_see_without_it`: action `frob` → `see == "codescout call doc help"`.
  - `see_never_replaces_the_tool_hint`: stdout `{"ok":false,"error":"e","hint":"h"}` → `hint == "h"` and `see` present.
  - `success_and_help_text_are_unchanged`: code 0 JSON, and code 2 plain text, come back byte-identical.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib --no-default-features with_see` — expect compile error.
- [ ] **Step 3: Implement** `with_see` and apply it in `outcome_of`.
- [ ] **Step 4: Run** the filter and all `cli::call` tests — pass. An existing test that compares a whole refusal body may need `see` added: update it only for that key.
- [ ] **Step 5: Verify by hand**: `codescout call doc '{"action":"frob"}'` shows `see`.
- [ ] **Step 6: Commit** `feat(call): every refusal of the door names the help that answers it (spec c60eb46a0dad14a6)`.

### Task 5: Prompt surfaces, then the gate

**Files:**
- Modify: the surfaces that name `codescout call doc --schema` as the way to learn fields: `src/prompts/mod.rs`, `src/prompts/guides/scripting.md`, `.codescout/system-prompt.md` (find them with `grep -rn 'call doc --schema' src .codescout`). Read `src/prompts/README.md` first.

- [ ] **Step 1:** Where a surface tells a reader how to learn the actions or fields, name `codescout call doc help [<action>]` first and keep `--schema` for the raw schema. Current-state wording only, no history.
- [ ] **Step 2:** Bump `ONBOARDING_VERSION` only if an `onboarding_prompt` slice or `builders.rs` changed (README rule); run the prompt tests (`scripts/with-slot.sh cargo test --lib --no-default-features prompts`), including `claude_md_stays_within_its_byte_budget`.
- [ ] **Step 3:** Run `./scripts/gate.sh` in the background; expect green.
- [ ] **Step 4:** Commit `docs(prompts): name codescout call doc help as the way to learn doc actions (spec c60eb46a0dad14a6)`; mark the spec `done` and close F-1 and F-2 as `fixed-verified` with the commit SHAs.
