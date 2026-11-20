---
id: '323cb52d9b593b2f'
kind: plan
status: draft
title: 'Nine doc actions leave the MCP list: Implementation Plan'
---

# Nine doc actions leave the MCP list: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** the `doc` tool advertises 9 actions over MCP instead of 18, and all 18 stay callable through the MCP call path, `codescout call doc` and `codescout py`. The advertised tool surface falls by at least 2351 characters.

**Architecture:** `Artifact.input_schema()` stays the full, callable schema, because the dispatcher, the door, `codescout py` and many tests read it as the list of every action. A new function `advertised_schema` (new module `src/librarian/advertised.rs`) subtracts the hidden actions and the parameters only they read. `advertised_mcp_tools` in `src/server.rs` calls it by tool name, as `librarian_param_aliases(tool_name)` is already called. The budget helper `advertised_surface` stops re-deriving the payload and counts what `advertised_mcp_tools` returns.

**Tech Stack:** Rust, serde_json.

**Spec:** the decision entry [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]] (step 2), the scouting entries [[2026-11-18-where-the-advertised-versus-callable-split-of-doc-goes-and]] and [[2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per]], and the question [[2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which]] (answer A).

## Global Constraints

- `Artifact.input_schema()`, `Artifact::call` and `codescout call doc --schema` do not change. The callable enum keeps 18 actions.
- The 9 hidden actions are exactly: `graft`, `state_at`, `rekey_prefix`, `gather`, `link`, `graph`, `list_stale`, `event_list`, `augment`.
- Do not edit `src/tools/core/types.rs`. A peer has uncommitted edits there (read 2026-11-19, `git diff --stat`: 8 insertions, 7 deletions), and a landing that touches it fails.
- `TOOL_SURFACE_CHAR_BUDGET` is a ceiling that the file's own log explains. See ruling R3 for this plan.
- Every code commit subject ends with `(doc actions A, Task N)`. Nothing is pushed. Work in a linked worktree (`scripts/worktree-*`); gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`.
- Write all text in English.

## Rulings made while writing this plan

- **R1 The advertised schema is a separate function, not an edit of `input_schema()`.** Many tests read `server.tools[..].input_schema()` as the list of every action (`is_write_classifies_every_action_outside_a_declared_read_set_as_a_write`, `every_write_call_is_refused_under_a_write_block`, `annotations_agree_with_is_write` and others). If `input_schema()` lost the 9 actions, those tests would stay green and lose their coverage of `graft`, `link`, `rekey_prefix` and `augment`, which write. Cost if wrong: none; a new function is one more name.
- **R2 The hidden parameters are an explicit table, not derived from the labels.** A derivation from the `<action>:` label (read on `doc-schema.json` of 2026-11-19) removes 18 parameters, and one of them is `augment`, the 2474-character object. Its label names `augment` only, but `create` reads it too (`create::Args` has an `augment` field), and `create` stays advertised. A rule from labels would silently break `create` with an augmentation. The explicit table has 17 parameters and reproduces the measured 2351 characters exactly (2257 for the parameters, 94 for the nine enum entries; computed 2026-11-19 on the schema of `codescout call doc --schema`). A test pins the one known gap, so a new parameter that is exclusive by label and absent from the table turns the suite red.
- **R3 The budget constant stays 57_574.** The freed room is what project 2 asked for. Lowering the constant to the measured total would return the room at once. The executor adds one entry to the log above the constant that records the measured total and the headroom, and says that the constant was kept on purpose. Cost if wrong: the operator prefers the ratchet; it is a one-line change.
- **R4 The description of `doc` does not change.** The `Inventory` contract (`tool_descriptions_name_every_action_they_claim_to_enumerate`) reads the callable enum and demands that the description names every action. The description keeps telling an agent that the nine actions exist, and the guide `librarian` carries their arguments. A pointer sentence costs about 130 characters and is not added. The measure of the rule (failed calls of the nine actions after they leave, read from `usage.db`) says if it must be added.
- **R5 The labels of kept parameters lose hidden tokens.** `scope` is labelled `find/list_stale:`. In the advertised schema the label becomes `find:`, so the advertised schema never names an action that its enum lacks. Only the label (the text before the first colon) changes; prose after it does not. Cost if wrong: a few characters of text.
- **R6 `advertised_actions()` becomes `callable_actions()`.** After this change "advertised" has two meanings, and the old name would lie. The test names that contain "advertised" stay, because docs cite them. Cost: a rename in three files.
- **R7 Unverified, and a stop condition:** the MCP call path accepts an action that is not in the advertised enum. The server does not validate input against `input_schema` (read: no call of `jsonschema` in `src/server.rs`; `call_tool_by_name` and `call_tool_inner` go to the adapter), but a client may. Task 7 checks it on the wire. If a client refuses the call, the nine actions are door-only, and the guide `librarian` (it teaches `doc(action="augment")` and others as MCP calls) must be corrected before the landing counts as done.

## Review Focus

- A parameter that a visible action reads is dropped from the advertised schema (silent loss for `get`, `find`, `create`, `update`, `move`, `delete`, `append_entry`, `update_entry` or `event_create`). Tasks 2 and 3.
- `input_schema()` loses an action by accident, so the door refuses it or the write-classification tests go blind. Task 3.
- An entry of the hidden table is not an action (a typo, or an action renamed later), so it hides nothing and nobody sees. Task 2.
- The budget helper measures a payload that the wire does not carry. Tasks 1 and 3.
- A hidden write action (`graft`, `link`, `rekey_prefix`, `augment`) loses its write guard when it is called over MCP. Task 3.

---

### Task 1: The budget helper counts the payload that `list_tools` builds

**Files:**
- Modify: `src/server.rs` (`advertised_surface`, in `mod tests`)

**Interfaces:**
- Consumes: `CodeScoutServer::advertised_mcp_tools(&self, caps: &ToolCapabilities) -> Vec<McpTool>`.
- Produces: `advertised_surface` keeps its signature `fn(&CodeScoutServer) -> Vec<(String, usize, usize, usize)>`, rows `(name, description_chars, schema_chars, annotation_chars)`.

- [ ] **Step 1:** run `scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture` and record the TOTAL line. Expected at `a3d0d6620`: 57444 (descriptions 7004, schemas 49683, annotations 757).
- [ ] **Step 2:** implement `advertised_surface` as a call of `server.advertised_mcp_tools(&caps)` with all capabilities true, counting the characters of each returned tool's description, its serialised `input_schema` and its serialised annotations. Delete the copy of the filter, the pin and the annotation steps, and the sentence "Keep this in step with `list_tools`".
- [ ] **Step 3:** run the same command. Expected: the same TOTAL and the same per-tool rows as in Step 1, character for character. A different number means the helper and the wire differed before this change; stop and record it as a finding.
- [ ] **Step 4:** run `scripts/with-slot.sh cargo test --lib tool_surface_under_budget annotations_reach_the_advertised_payload`. Expected: both pass.
- [ ] **Step 5:** commit `refactor(server): the budget helper counts the payload list_tools builds (doc actions A, Task 1)`.

### Task 2: `advertised_schema` subtracts the hidden actions

**Files:**
- Create: `src/librarian/advertised.rs`
- Modify: `src/librarian/mod.rs` (declare `pub(crate) mod advertised;`)

**Interfaces:**
- Produces: `pub(crate) const DOC_HIDDEN: &[(&str, &[&str])]`, one entry per hidden action with the parameters that only it reads: `graft` (`from_id`, `into_id`), `state_at` (`commit`, `timestamp`), `rekey_prefix` (`from`, `to`), `gather` (none), `link` (`src_id`, `dst_id`, `rel`), `graph` (`depth`, `rels`, `include_events`), `list_stale` (`threshold_hours`), `event_list` (`kinds`, `since`, `until`), `augment` (`merge`). The `augment` parameter is not in the table: `create` reads it.
- Produces: `pub(crate) fn advertised_schema(tool_name: &str, schema: serde_json::Value) -> serde_json::Value` — returns `schema` unchanged unless `tool_name == "doc"`.
- Produces: `fn without_actions(schema: Value, hidden: &[(&str, &[&str])]) -> Value` — removes each hidden action from `properties.action.enum`, removes the listed properties (and their names from `required` if present), and strips hidden tokens from the label of each remaining property (the text before the first `:`, split on `/`); a label that would become empty is not possible for a kept property, because it has at least one visible token.

- [ ] **Step 1: write the failing tests** (unit tests in the module, with `Artifact.input_schema()` as input and `advertised_schema("doc", ..)` as subject):
  - `the_nine_actions_leave_the_enum`: the advertised enum is exactly `find, get, create, update, move, delete, append_entry, update_entry, event_create`, in that order.
  - `the_removed_properties_are_exactly_the_seventeen`: callable property names minus advertised property names, sorted, equal the 17 names of the table.
  - `a_parameter_a_visible_action_reads_survives`: `id`, `augment`, `event`, `scope`, `limit`, `force`, `entry`, `patch`, `filter` are in the advertised schema, and so is every property whose label names at least one visible action and is not in the table.
  - `the_labels_of_the_advertised_schema_name_only_advertised_actions`: for each property, every label token that is an action of the callable enum is in the advertised enum. `scope` reads `find:` and `force` reads `update/delete:`.
  - `the_one_known_label_gap_is_pinned`: the set of properties whose label names hidden actions only and that are absent from the table equals `{augment}`. A new one fails with the message to read R2.
  - `every_hidden_entry_is_a_callable_action`: each action of the table is in `Artifact.input_schema()`'s enum, and the table is not empty.
  - `other_tools_pass_through`: `advertised_schema("librarian", s) == s` for the `librarian` schema.
- [ ] **Step 2:** run `scripts/with-slot.sh cargo test --lib advertised::` — expected: FAIL, function not defined.
- [ ] **Step 3:** implement the three items above in `src/librarian/advertised.rs`. Approach: work on the `Value` map in place; split labels on the first `:` of `description` and on `/`.
- [ ] **Step 4:** run the same command — expected: PASS. Mutation check (by hand, then undo): change the label rule to "any token hidden removes the property" and see `a_parameter_a_visible_action_reads_survives` turn red (`scope`).
- [ ] **Step 5:** commit `feat(librarian): advertised_schema hides actions without removing them (doc actions A, Task 2)`.

### Task 3: `list_tools` advertises the subtracted schema; the callable list stays full

**Files:**
- Modify: `src/server.rs` (`advertised_mcp_tools`)
- Test: `src/server.rs` (`mod tests`), `tests/cli_call.rs`

**Interfaces:**
- Consumes: `crate::librarian::advertised::advertised_schema(&str, Value) -> Value`.

- [ ] **Step 1: write the failing tests:**
  - `list_tools_advertises_nine_doc_actions`: the `doc` tool of `advertised_mcp_tools(&all_caps)` has an `action` enum of 9; `server.tools`' `doc.input_schema()` still has 18.
  - `the_budget_counts_the_subtracted_doc_schema`: the `doc` row of `advertised_surface` has fewer schema characters than `doc.input_schema()` with the `workspace` pin injected, by at least 2351. (It fails if the helper re-derives the payload.)
  - `a_hidden_action_still_reaches_its_arm_over_the_server_call_path`: `call_tool_by_name("doc", {"action": "state_at"})` fails for its own reason (a missing `id`), not with `unknown action`. Repeat for the other 8 actions in one loop, with the same assertion as `every_advertised_action_reaches_a_dispatch_arm`.
  - `a_hidden_write_action_keeps_its_guard`: `LibrarianAdapter::is_write` and `is_destructive` answer as before for `graft`, `link`, `rekey_prefix` and `augment` (the existing tests `the_gate_holds_exactly_the_applied_destructive_shapes` stay green and are the oracle).
  - in `tests/cli_call.rs`: `codescout call doc --schema` prints an enum with 18 actions and contains `graft`; `codescout call doc '{"action":"graph"}'` does not answer `unknown action`.
- [ ] **Step 2:** run them — expected: the first two FAIL, the others PASS (they pin what must not change).
- [ ] **Step 3:** in `advertised_mcp_tools`, replace `let schema = t.input_schema();` by `let schema = crate::librarian::advertised::advertised_schema(t.name(), t.input_schema());`. The `workspace` pin injection stays after it.
- [ ] **Step 4:** run `scripts/with-slot.sh cargo test --lib` for `server::` and `librarian::`, and `scripts/with-slot.sh cargo test --test cli_call`. Expected: all pass, including `tool_descriptions_name_every_action_they_claim_to_enumerate` and `every_action_labelled_schema_key_is_honored_by_that_action`.
- [ ] **Step 5:** run `tool_surface_report_lengths`. Expected: TOTAL at most 57444 − 2351 = 55093 (smaller by the stripped labels). Record the exact total and the `doc` row.
- [ ] **Step 6:** commit `feat(server): list_tools advertises nine doc actions (doc actions A, Task 3)`.

### Task 4: the name `advertised_actions` becomes `callable_actions`

**Files:**
- Modify: `src/librarian/tools/artifact.rs`, `src/cli/py/mod.rs`, `src/cli/doc.rs`

- [ ] **Step 1:** rename `advertised_actions` to `callable_actions` with `edit_code` (rename), then update its doc comment to say it is the full list that the door and `codescout py` accept. Rename the local variables `advertised` that hold its result in the same three files.
- [ ] **Step 2:** run `scripts/with-slot.sh cargo test --lib` for `artifact::`, `cli::py` and `cli::doc`. Expected: pass. Test names stay.
- [ ] **Step 3:** commit `refactor(librarian): callable_actions names the full action list (doc actions A, Task 4)`.

### Task 5: the budget log records the change

**Files:**
- Modify: `src/server.rs` (the doc comment above `TOOL_SURFACE_CHAR_BUDGET`)

- [ ] **Step 1:** add one entry, in the style of the existing ones, headed "**Kept 2026-11-19, 57_574, after nine `doc` actions left the advertised list.**" It gives the measured total of Task 3 Step 5, the headroom (57_574 minus that total), the 2351 of the experiment, and the reason: R3.
- [ ] **Step 2:** run `tool_surface_under_budget`. Expected: pass.
- [ ] **Step 3:** commit `docs(server): record the room the nine doc actions freed (doc actions A, Task 5)`.

### Task 6: `get_guide("scripting")` says that the hidden actions work

**Files:**
- Modify: `src/prompts/guides/scripting.md`

- [ ] **Step 1:** read `src/prompts/README.md` for the rules of a guide edit (size cap, repo-neutral text, `ONBOARDING_VERSION`).
- [ ] **Step 2:** after the line that names `help(doc)` and `codescout call doc --schema`, add: the MCP schema of `doc` lists only the common actions; `graft`, `state_at`, `rekey_prefix`, `gather`, `link`, `graph`, `list_stale`, `event_list` and `augment` also work, and `--schema` prints all 18.
- [ ] **Step 3:** run `scripts/with-slot.sh cargo test --lib prompts::`. Expected: pass.
- [ ] **Step 4:** commit `docs(prompts): the scripting guide names the doc actions that left the MCP list (doc actions A, Task 6)`.

### Task 7: the wire check and the records (operator-gated)

- [ ] **Step 1:** run the gate `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` in the worktree. Expected: green.
- [ ] **Step 2:** ask the operator to land on `experiments` and to run `./scripts/rb.sh` then `/mcp` (the shared checkout holds a peer's uncommitted `src/tools/core/types.rs`, which `rb.sh` would build).
- [ ] **Step 3:** after `/mcp`, load the schema of `mcp__codescout__doc` with ToolSearch. Expected: the `action` enum has 9 entries and no `from_id`. Then call `doc(action="graph", id=<a real id>, depth=1)` over MCP. Expected: it answers with edges, not a client or server refusal. If it is refused, apply R7.
- [ ] **Step 4:** run `codescout call doc '{"action":"list_stale"}'` and read the new `call:doc` row in `usage.db`. Expected: one row, the first of the nine actions seen by the door.
- [ ] **Step 5:** update the decision entry (step 2 done, SHA, patch-id) and file the measure of the rule as a residual: failed calls per hidden action, over MCP and `call:doc`, 14 days after the rebuild.
