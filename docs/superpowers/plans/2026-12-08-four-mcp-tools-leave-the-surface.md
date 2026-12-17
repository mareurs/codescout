---
anchors:
- src/tools/core/write_ack.rs#resolve_write_or_capture sha256:8bc940a706c6d263e050f75e9abb407f0ad6599689c317be7e6d6b4ab193f43d
- src/agent/project_sync.rs#sync_once sha256:0d585e6d3f6ecb7d3cc98f0436a47bb28f93f0100e0d8aa76c8f5f99f19ba2b7
- src/cli/index.rs#index_project_on sha256:bf8a05b57d1abcb573aad4a18a94354f08880eb4cac2791880500a4b2192129c
- src/cli/call.rs#CALLABLE_TOOLS sha256:6db9d6680b0d2e758efd5e3789932b1dfe023a8192b0a0bb0c0d4405f7468340
- src/tools/onboarding.rs#Onboarding sha256:4748e17adbb3224184598d75f4c1676dd2527f3f367f22270b7e97ba1e4b6f8e
---

# Four MCP Tools Leave the Surface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Take `approve_write`, `onboarding`, `index` and `doc`/`librarian` out of the MCP tool list, and give each job one remaining method: the `@ack_*` write handle, `codescout onboard`, `codescout index`, and the door (`codescout call doc`, `codescout box`, `codescout py`).

**Architecture:** One rule joins the four removals: a rare lifecycle operation (onboarding, indexing, ledger work) lives in the CLI, and an agent reaches it through `run_command`. Frequent work stays in MCP tools. Each CLI command reuses the code of the MCP tool it replaces: it builds a server `crate::tools::ToolContext` the way `src/cli/concept_replay.rs:167` does and calls the same tool struct, so no behaviour is copied. The additive tasks (1, 3, 4) land before the removals (2, 5, 6), so no surface ever names a tool that is gone.

**Tech Stack:** Rust (clap, tokio, rmcp), the codescout-companion hooks (Node `.mjs`), the buddy data files.

**Spec:** No separate spec. The decisions were made with the operator on 2026-12-08 and are recorded below as D1–D6. The usage evidence is from `scripts/probe_tool_surface.py` on this checkout (2026-11-08..12-08, 244,571 calls) and a sweep of 35 `usage.db` files under `~/work`.

## Decisions (the spec of this plan)

- **D1 — `approve_write` goes.** `create_file` and `edit_file` already turn an out-of-root write into an `@ack_*` handle (`src/tools/core/write_ack.rs`). `edit_code` does not: it calls `resolve_write_path_for`, and `validate_write_path` (`src/util/path_security.rs:990`) tells the agent to call `approve_write`. `edit_code` gets the ack path, then the tool goes. Two methods for one job violate IRON LAW 1.
- **D2 — `onboarding` becomes `codescout onboard [--project <dir>] [--repo-name <name>]`.** `--repo-name` replaces MCP elicitation of the repo name. The CLI context has `peer: None`, so the tool takes its existing no-client path (`NOT_SCANNED_NO_CLIENT`). `workspace(activate)` on a project that is not onboarded names the command.
- **D3 — `index` becomes `codescout index [--force] [--status] [--verify]`.** `cancel` goes with no replacement (1 call in all recorded data). The CLI build must route a linked worktree to the delta index exactly as `index(action="build")` does: today `cli::index::index_project_on` calls `sync_project`, while the server path goes through `agent::project_sync::sync_once` (`src/agent/project_sync.rs:98`), which sends a worktree to `sync_worktree` under `<main>@<worktree>`.
- **D4 — `doc` and `librarian` leave MCP in every project, not only where `[librarian] doc_over_mcp = false`.** They are not registered as MCP tools at all. The door is unchanged (`CALLABLE_TOOLS = ["doc", "librarian"]`, `src/cli/call.rs:59`). The `memory` box route keeps its in-process `doc` (`agent.set_box_doc`, `src/server.rs:481-487`). The `doc_over_mcp` key and capability go; a `project.toml` that still sets the key must load.
- **D5 — the external consumer repository is changed by its own session, not by this plan.** Its task sessions lose `doc find/get` (`consumer/src/agent-gate.ts:973-974`) and read the boxes as files with `read_file`/`grep`. Task 8 sends the notice.
- **D6 — kept on purpose:** `tree`, `search_by_description`, `call_graph`, `symbol_at`, `get_guide`. Re-measure them in 30 days.

## Global Constraints

- Agent-facing prompt text states the current situation only, with no history ("was removed", "formerly") — `src/prompts/README.md`.
- A behaviour change updates every prompt surface in the same commit: `src/prompts/`, `.codescout/system-prompt.md`, hint strings, guides.
- No alias shim for a removed tool: a call by its name returns the MCP unknown-tool error (precedent: the 2026-09-02 collapse, `the_registry_is_exactly_the_post_collapse_surface`).
- Repository text is English.
- Each task ends with `scripts/with-slot.sh cargo test <filter>` green for its tests; `./scripts/gate.sh` runs once, at Task 8.
- Commit each task at once, staging each path by name (`docs/conventions/shared-checkout-commit-sequence.md`).

## Review Focus

1. **`edit_code` rename across files outside the root.** A rename touches many files through LSP edits; a capture-and-replay of one input cannot cover them. Expected: rename refuses an out-of-root file with a message that names no removed tool. Test in Task 1.
2. **A `project.toml` with `doc_over_mcp = true` or `false` after Task 6.** Expected: it loads, and nothing is advertised. Test in Task 6.
3. **`codescout index` in a linked worktree whose main checkout was never indexed.** Expected: the same refusal text the MCP build gave, exit non-zero. Test in Task 3.
4. **`codescout onboard` on an already-onboarded project.** Expected: the one-line status, exit 0, no write. Test in Task 4.
5. **A hint or guide that still names `index(`, `onboarding(`, `approve_write(` or `doc(`.** Expected: none on any prompt surface. Pinned by adding the names to `DEPRECATED_TOOL_NAMES` in Tasks 2, 5 and 6.

---

### Task 1: `edit_code` turns an out-of-root write into an `@ack_*` handle

**Files:**
- Modify: `src/tools/symbol/edit_code.rs` (`EditCode/call`, `do_replace`, `do_insert`, `do_remove`; `do_rename` only for its refusal text)
- Modify: `src/util/path_security.rs:975-995` (refusal text)
- Test: `src/tools/symbol/tests.rs`

**Interfaces:**
- Consumes: `maybe_replay_ack(ctx, input, tool_name) -> anyhow::Result<Value>` and `resolve_write_or_capture(ctx, tool_name, &input, path) -> anyhow::Result<WriteOutcome>` with `WriteOutcome::{Write(PathBuf), Pending(Value)}` (`src/tools/core/write_ack.rs`).
- Produces: `edit_code` answers an out-of-root `replace`/`insert`/`remove` with the `pending_ack` envelope; a replay with the handle in `path` performs the edit.

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test]
async fn edit_code_outside_the_root_returns_an_ack_handle_and_the_replay_writes() {
    // fixture: a project root and a .rs file in a sibling temp dir outside it
    // 1st call: edit_code(action="replace", path=<outside>, symbol="f", body=...) 
    //   -> result["pending_ack"] present, handle starts with "@ack_", file unchanged
    // 2nd call: edit_code(path=<handle>) -> ok, file contains the new body
}

#[tokio::test]
async fn edit_code_rename_outside_the_root_refuses_without_naming_approve_write() {
    // edit_code(action="rename", path=<outside>, ...) -> error text
    // assert!(!err.contains("approve_write"));
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `scripts/with-slot.sh cargo test edit_code_outside_the_root edit_code_rename_outside_the_root`
Expected: FAIL — the first gets the `approve_write` refusal, the second finds `approve_write` in the text.

- [ ] **Step 3: Implement**

In `EditCode/call`, run `maybe_replay_ack(ctx, input, "edit_code")` first, as `CreateFile/call` does (`src/tools/create_file.rs:105`). In `do_replace`, `do_insert` and `do_remove`, resolve the path with `resolve_write_or_capture(ctx, "edit_code", &input, rel_path)` in place of `resolve_write_path_for`, and return the `Pending` envelope as is. `do_rename` keeps `validate_write_path`. The refusal at `path_security.rs:990` becomes: `write denied: '<raw>' is outside the project root. edit_file, create_file and edit_code answer such a write with an @ack_* handle; re-run the call with that handle as path.`

- [ ] **Step 4: Run the tests and see them pass**

Run: `scripts/with-slot.sh cargo test edit_code_ write_ack validate_write_path`
Expected: PASS. `validate_write_path_outside_root_mentions_approve_write` now fails; rename it to `validate_write_path_outside_root_names_the_ack_handle` and assert `contains("@ack_")`.

- [ ] **Step 5: Commit** — `feat(edit_code): an out-of-root write answers with an @ack_* handle, like edit_file and create_file`

### Task 2: `approve_write` leaves the tool list

**Files:**
- Delete: `src/tools/approve_write.rs`
- Modify: `src/server.rs:439` (registry), `src/tools/mod.rs`, `src/tools/core/types.rs:420` (`WRITE_ROOT_ANNOTATION_EXEMPT` keeps `register_library` only), `src/tools/core/params.rs`, `src/agent/mod.rs`, `src/prompts/shape_census.txt`, `docs/manual/src/concepts/security.md`, `docs/manual/src/tools/workflow-and-config.md`, `docs/manual/src/tools/overview.md`, `tests/test_policy_loop_speedup.py`, `tests/test_probe_mechanism_tools_registry.py`, `bundled/codex_history.py`
- Test: `src/server.rs` (`the_registry_is_exactly_the_post_collapse_surface`, `server_registers_all_tools`), `src/prompts/mod.rs` (`DEPRECATED_TOOL_NAMES`)

**Interfaces:**
- Consumes: Task 1 (every write tool now has the ack path).
- Produces: a registry without `approve_write`. The session write-root set that `maybe_replay_ack` fills stays.

- [ ] **Step 1: Update the pins first** — remove `approve_write` from the expected list in `the_registry_is_exactly_the_post_collapse_surface` and `server_registers_all_tools`, add it to that test's dead list and to `DEPRECATED_TOOL_NAMES` as `"approve_write("`.
- [ ] **Step 2: Run them and see them fail** — `scripts/with-slot.sh cargo test the_registry_is_exactly server_registers_all_tools reader_docs_contain_no_retired_call_forms`. Expected: FAIL, `approve_write` still registered and still named.
- [ ] **Step 3: Delete the tool and every mention** — `grep -rn approve_write src tests bundled docs/manual .codescout/system-prompt.md` must return only the dead-list entries and history files under `docs/` that are not prompt surfaces. Tests that exercise `approve_write` as a way to widen the sandbox (`a_pinned_approve_write_under_read_only_lifts_nothing_for_unpinned_callers`, `an_approved_root_cannot_widen_a_write_past_a_read_only_guard`, `file_write_enabled_disabled_blocks_approve_write`) are rewritten to widen through an ack replay, keeping their assertions.
- [ ] **Step 4: Run** — `scripts/with-slot.sh cargo test path_security write_ack server::tests`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(tools): approve_write leaves the tool list; the @ack_* handle is the one way to write outside the root`

### Task 3: `codescout index` builds a worktree delta and gains `--status` and `--verify`

**Files:**
- Modify: `src/cli/index.rs`, `src/main.rs:532-541` (`Commands::Index`), the clap definition of `Index`
- Modify: `src/agent/project_sync.rs` (make `sync_once` callable from `cli`: `pub(crate)`)
- Create: `src/cli/tool_ctx.rs` — `pub(crate) async fn server_tool_ctx(root: &Path) -> anyhow::Result<crate::tools::ToolContext>`, the construction now inline at `src/cli/concept_replay.rs:167-178`; `concept_replay` calls it.
- Test: `tests/cli_index.rs` (create)

**Interfaces:**
- Consumes: `sync_once(root: PathBuf, project_id: String, force: bool, ignore_patterns: Vec<String>) -> anyhow::Result<(SyncReport, String)>`; the tool structs `IndexStatus` and `IndexVerify` (`src/tools/semantic/index.rs:434`, `:898`).
- Produces: `codescout index [-p DIR] [--force]` (build), `codescout index --status`, `codescout index --verify` — each prints the JSON the MCP action returned, exit 0 on an answer, 1 on an error. `--status` and `--verify` conflict with each other and with `--force`. `server_tool_ctx` is used again by Task 4.

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test]
async fn cli_index_in_a_linked_worktree_writes_the_delta_id() {
    // fixture: linked_worktree_layout() as in src/tools/semantic/worktree_store_tests.rs
    // index main, then run the CLI build in the worktree
    // assert the store holds chunks under worktree_ids(&main, &wt).1 ("proj@wtname")
    // and none under the worktree's own project name
}
#[test] fn cli_index_status_prints_the_status_json()   // stdout parses; has "indexed"
#[test] fn cli_index_verify_prints_the_verify_json()   // stdout parses; has the verdict field IndexVerify returns
#[test] fn cli_index_status_and_force_conflict()       // exit 2, clap error
```

- [ ] **Step 2: Run and see them fail** — `scripts/with-slot.sh cargo test --test cli_index`. Expected: FAIL (the delta test finds chunks under the wrong id; the flags do not exist).
- [ ] **Step 3: Implement** — the build path calls `sync_once`; the status and verify paths build `server_tool_ctx(root)` and call `IndexStatus.call(json!({}), &ctx)` / `IndexVerify.call(json!({}), &ctx)`.
- [ ] **Step 4: Run** — `scripts/with-slot.sh cargo test --test cli_index concept_replay`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(cli): codescout index builds a worktree's delta index and reads status and verify`

### Task 4: `codescout onboard`

**Files:**
- Create: `src/cli/onboard.rs` — `pub async fn run(args: OnboardArgs) -> anyhow::Result<()>`
- Modify: `src/main.rs` (`Commands::Onboard(OnboardArgs)`), `src/cli/mod.rs`
- Test: `tests/cli_onboard.rs` (create)

**Interfaces:**
- Consumes: `server_tool_ctx` (Task 3); `Onboarding` and its `call_content` (`src/tools/onboarding.rs:300-598`).
- Produces: `codescout onboard [-p DIR] [--repo-name NAME]`. It prints the text block `call_content` returns (the `summary`/`instructions` JSON, or the workspace prompt-file instructions), exit 0; on error, the error text and exit 1. `--repo-name` passes `{"repo_name": NAME}`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn cli_onboard_on_a_fresh_project_prints_the_instructions()     // stdout JSON has "instructions"
#[test] fn cli_onboard_on_an_onboarded_project_prints_one_status_line() // no new file under .codescout/
#[test] fn cli_onboard_repo_name_writes_repo_toml()                      // .codescout/repo.toml at the git root holds the name
#[test] fn cli_onboard_never_scans_without_a_client()                    // repo_name block carries NOT_SCANNED_NO_CLIENT text
```

- [ ] **Step 2: Run and see them fail** — `scripts/with-slot.sh cargo test --test cli_onboard`. Expected: FAIL, no such subcommand.
- [ ] **Step 3: Implement** — `run` builds `server_tool_ctx`, calls `Onboarding.call_content(input, &ctx)`, prints each text content.
- [ ] **Step 4: Run** — `scripts/with-slot.sh cargo test --test cli_onboard onboarding`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(cli): codescout onboard runs onboarding from the shell`

### Task 5: `index` and `onboarding` leave the tool list

**Files:**
- Modify: `src/server.rs:438,450` (registry), `src/tools/semantic/index.rs` (the `Index` dispatcher struct goes; `IndexProject`, `IndexStatus`, `IndexVerify` stay for the CLI), every hint that names `index(` or `onboarding(` (find them: `grep -rnE 'index\(action|onboarding\(' src .codescout/system-prompt.md`), the `workspace(activate)` not-onboarded hint, the `search_by_description` not-indexed hint, `src/server.rs:686` if the withhold logic names `index`
- Modify: `docs/manual/src/tools/*.md` entries for both tools
- Test: registry pins, `DEPRECATED_TOOL_NAMES`

**Interfaces:**
- Consumes: Tasks 3 and 4.
- Produces: hints that say `Run codescout index` / `Run codescout onboard` (through `run_command`).

- [ ] **Step 1: Update the pins** — drop both names from the registry lists, add them to the dead list, add `"index(action"` and `"onboarding("` to `DEPRECATED_TOOL_NAMES`.
- [ ] **Step 2: Run and see them fail** — `scripts/with-slot.sh cargo test the_registry_is_exactly reader_docs_contain_no_retired_call_forms`.
- [ ] **Step 3: Remove the registrations and rewrite each hint** to the CLI form. A test that called the MCP `index` to set up a fixture calls `IndexProject` directly.
- [ ] **Step 4: Run** — `scripts/with-slot.sh cargo test index onboarding workspace semantic_search prompts`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(tools): index and onboarding leave the tool list; codescout index and codescout onboard take their jobs`

### Task 6: `doc` and `librarian` leave MCP in every project

**Files:**
- Modify: `src/server.rs:479-489` (do not `tools.extend(adapters)`; keep `set_box_doc`), `src/server.rs:1592-1599` and `src/tools/core/types.rs` (`ToolCapabilities.doc_over_mcp` goes), `src/config/project.rs:601-623` (`LibrarianSection.doc_over_mcp` goes; the key is tolerated on load like the other removed keys at `:1618`), `src/agent/mod.rs:2244-2340`, `src/prompts/mod.rs` (every `doc_over_mcp` branch keeps its door form), `src/tools/librarian_adapter.rs:196` (the advertised-versus-callable split exists only for MCP: remove what only `list_tools` used), `.codescout/project.toml` (drop `doc_over_mcp = false`)
- Test: `src/server.rs` (`doc_over_mcp_false_hides_the_librarian_tools_from_the_list_and_nothing_else` and `list_tools_advertises_nine_doc_actions` are replaced), `src/config/project.rs`, `tests/doc_tool_refs.rs`, `tests/cli_call.rs`

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: no MCP tool named `doc` or `librarian`; `codescout call doc|librarian` unchanged; `memory` box actions unchanged.

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test]
async fn doc_and_librarian_are_not_mcp_tools_in_any_project() {
    // a default project (no [librarian] section): call_tool_by_name("doc", ...) -> unknown-tool error;
    // advertised_mcp_tools(...) names neither
}
#[tokio::test]
async fn the_memory_box_route_still_reaches_doc() {
    // memory(box=..., action="list") on a fixture box -> ok, entries listed
}
#[test]
fn a_project_toml_that_still_sets_doc_over_mcp_loads() {
    // both "doc_over_mcp = true" and "= false" parse; ProjectConfig has no such field
}
```

- [ ] **Step 2: Run and see them fail** — `scripts/with-slot.sh cargo test doc_and_librarian_are_not the_memory_box_route a_project_toml_that_still_sets`.
- [ ] **Step 3: Implement**; the refusal note (`door_note`, `src/server.rs:2616`) always applies; `DOOR_RULE` is always in the status block.
- [ ] **Step 4: Tighten the ratchet** — run `cargo test --lib tool_surface_report_lengths -- --nocapture`, set `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs:6682`, now 40_993) to the new total plus the margin the comment above it prescribes.
- [ ] **Step 5: Run** — `scripts/with-slot.sh cargo test server config prompts memory --test cli_call --test doc_tool_refs`. Expected: PASS.
- [ ] **Step 6: Commit** — `feat(server): doc and librarian are door-only in every project`

### Task 7: the companion plugin and buddy speak the CLI forms

Repository: `../claude-plugins`. Its own tests run there.

**Files (from `grep -rnE 'approve_write|onboarding\(|index\(action|mcp__codescout__(doc|librarian|index|onboarding)'` on 2026-12-08):**
- Modify: `codescout-companion/hooks/` — the `worktree-activate` text (`index(action="build")` → `run_command("codescout index")`), `session-start.mjs` (onboarding hint → `codescout onboard`; closes `docs/boxes/bugs/bugs/2026-12-02-sessionstart-onboarding-hint-teaches-the-old-onboarding.md`), `subagent-guidance.mjs`, `core/post-tool.mjs`, `observation-contract.mjs`
- Modify: `codescout-companion/hooks/core/fixtures/post-tool.json`, `codescout-companion/contracts/operation-observation-v1.schema.json`, `codescout-companion/README.md`, `codescout-companion/skills/tracker-hygiene/SKILL.md` and `references/catalog-repair.md`
- Modify: `buddy/data/cs_rules.md`, `buddy/tests/test_cs_heuristics.py`, `sdd/hooks/hooks.json` and its tests, `tests/test-worktree-activate.sh`, `tests/lib/test_skill_contract_calls.py`
- Leave: `effort-steering/spikes/**`, `docs/**` history.

- [ ] **Step 1:** Update the fixture and test expectations to the CLI forms; run the repo's tests; see them fail.
- [ ] **Step 2:** Change the hook and data text; run the tests; see them pass.
- [ ] **Step 3:** Commit in `claude-plugins`, after Task 8's `./scripts/rb.sh` has put the new binary on the machine, so no hook names a command the installed binary lacks.

### Task 8: gate, measure, release, notify

- [ ] **Step 1:** `./scripts/gate.sh` in this checkout. Expected: green.
- [ ] **Step 2:** `python3 scripts/probe_tool_surface.py` — record tools and TOTAL before (18 tools, 26,511 chars on 2026-12-08 with `doc_over_mcp = false`) and after in the commit message.
- [ ] **Step 3:** `./scripts/rb.sh`, then `/mcp`; call each remaining tool once and run `codescout index --status`, `codescout onboard` once (RELEASE.md "read the live output of any tool-facing change").
- [ ] **Step 4:** Commit Task 7.
- [ ] **Step 5:** Post a session-bridge notice to the repository and a direct notice to the external consumer session: the tool names that left, the CLI forms, D5, and the SHA of the release commit (the external consumer matches its gate lists to it; its residual is `consumer/residuals` `2026-12-08-agent-gate-codescout-drops-the-mcp-tools-doc-librarian-index`).
