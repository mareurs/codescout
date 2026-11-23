---
id: '6e5b5c8ee5e08d48'
kind: plan
status: draft
title: 'Artifact Identity Plan E4c-1: Expand — key and rel_path in every output, consumers moved, CLI on the derived index'
owners:
- marius
---

# Artifact Identity Plan E4c-1: Expand — `key` and `rel_path` in outputs, consumers moved, CLI on the derived index

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the `doc` outputs that name a document a `key` and a repo-relative `rel_path` (derived `get`, `find`, `workspace_state_at`; `create` results), move the in-repo consumers that read `id` or `abs_path` onto them, and put the CLI (`codescout doc …`, `codescout call doc`) on the derived index, all without removing `id` or `abs_path` (the removal, G6 proper, is E4c-2 at the cutover window).

**Architecture:** E4a and E4b made the server read the derived index and added an additive `key`. This plan is the *expand* half of an expand/contract migration: new fields first, consumers second, removal last and separate. The CLI joins the server's read path through the one dispatcher that already resolves keys (`Artifact::call`), so keys work on every CLI verb and the CLI reads what the server reads.

**Tech Stack:** Rust (`src/librarian/tools/*`, `src/cli/*`), Python box scripts (`src/cli/py/codescout.py`, `.codescout/scripts/**`), the derived index (`derived.db`, schema v3).

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (G6 at lines 71-72, anti-goal :91, test duty :379-381, consumer rule :317-320, order :386-390). **Scout:** the full report is `docs/research/data/2026-11-19-e4c-consumers-scout-full.txt` (file:line evidence, read at `c93e1abf9`). **Handoffs:** `docs/research/2026-11-17-artifact-identity-plan-e4a-execution-state.md` ("Duties for E4b to E8", E4c) and `docs/research/2026-11-18-artifact-identity-plan-e4b2-execution-state.md` (id `1623454a80f8da4c`). **Plan review (Opus, 2026-11-19):** "rework, then approve"; 2 Critical and 9 Important findings, all applied below.

## Global Constraints

- `id` and `abs_path` stay in every output that has them today. Nothing in this plan removes a field (E4c-2 removes them at the cutover window).
- Output changes are additive: a new key may appear; an existing key keeps its name, type and value. **One deliberate exception:** the derived `find` stops omitting a `None` key and shows `key: null` (R4).
- An old-path **read** output (`get`, `find`, `workspace_state_at`) gains no new field. `create` results gain `rel_path` (and `key` where the key space gives one) on every path, because writes have no derived split.
- `update` results, `state_at` results and `graph` nodes do not change (R5, R4). A result that names no path keeps the guide router sending `update` to `librarian` (`adapter.rs:750-754`).
- No change to a tool description or schema string (`server::tests::tool_surface_under_budget` has 16 bytes of headroom). Guides and the manual may change; a guide text follows `src/prompts/README.md` (current situation only, no history words).
- Use `TMPDIR=/dev/shm` for every cargo test; targeted runs use `scripts/with-slot.sh cargo test --lib <one filter>`; the gate is `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on the exact commit that lands. A stray `/home/marius/.cache/cc-tmp/.git` turns tests red without `TMPDIR=/dev/shm`.
- Every task's verify list includes `cargo test --test result_caps` when it adds a constant (the E4b-2 lesson: a cap-class red hid for four tasks) and the routing pins `a_status_update_keeps_the_librarians_anti_wipe_sections_first` (`src/server.rs:17975`) and `tracker_paths_route_to_the_tracker_guide_and_nothing_else_does` (`adapter.rs:2461-2484`) whenever a result shape changes.
- A hook blocks `git commit -- <path>`: stage with `git add`, review with `git diff --cached --stat` in a separate call, then a plain `git commit -m`.
- Tool calls into the worktree need `workspace="<absolute worktree path>"`. A codescout call may start a language-server mux and write `target/` or a stray `.codescout/` in the worktree; the controller cleans these before removal.

## Review Focus

1. A document whose file name gives no key: `key` is `null` (get, find, workspace_state_at on the derived path) and `rel_path` is present; a consumer reading `key` must not crash on `null` (box scripts, `format.rs`). Pinned in Tasks 1 and 5.
2. The CLI run from a subdirectory of an opted-in repository, from a linked worktree, and with `--project` naming another repository: scope and ids follow R7 (the CLI's `current_project` differs from the server's: canonicalised cwd or `--project`, not climbed; umbrellas from the global registry only). Pinned in Task 4.
3. The CLI in a project that is not opted in, or has no git: old path, no `derived.db` created, output unchanged (Task 4).
4. A hook-run CLI process on an opted-in checkout with no `derived.db`: the first read builds the index (5 to 18 s measured in E4a/E4b-1). Task 4 measures it, including a box verb (three processes); the hook timeouts are the companion repository's to check.
5. `codescout doc update|move|link|augment|event create|event list --id <key>`: a key shared by two files is refused naming both holders; a key nobody holds is refused naming the scope; a refused key leaves no audit stamp (Task 3).

## Rulings (R1-R10)

- **E4c1-R1 Scope.** In: `key` and `rel_path` on derived `get`, `find` and `workspace_state_at` items and on `create` results (all paths); `rel_path` in the `name_the_target` additions; the CLI through `Artifact::call`; the CLI on `DerivedSource::Checkout`; the in-repo consumers that read a path or an id (`codescout.py:_record_created`, the three box scripts, `src/cli/format.rs`); the guide sentence `src/prompts/guides/librarian.md:20` and `scripting.md`; manual and gate. Out (E4c-2, cutover window, needs other repositories or sessions): removal of `id`, `abs_path` and the other hex-id fields (`artifact_id`, `src_id`, `dst_id`, `previous_id`, `requested_id`, `tracker_id`, `mutates_artifacts`, `supersession_chain`); `goal-stop-hook.mjs`, `constitution-guard.mjs`, the reconnaissance recipe and the sdd commands (companion repository); `constitution_check` and `goal_aggregation` (direct whole-catalog reads, not tool output); `bundled/file-provenance.py`; `audit_doc_refs` and `legibility_scan` internal `items[0].id` reads; the decision whether `append_entry`'s `id` (the entry token `PREFIX-N`) is in the removal; the rewording of the old-path `reindex` refusals. Cost if wrong: the operator wants one of these here; each is a further task.
- **E4c1-R2 Branch.** Worktree `.worktrees/e4c-consumers-20261119`, branch `feat/e4c-consumers-20261119` from `integration/identity-e4-e8-20261117` at `c93e1abf9`. It lands by `git fetch . <sha>:integration/identity-e4-e8-20261117` after the gate runs green on the exact merged commit (merge `experiments` into the branch first; it moves). Nothing reaches `experiments` before the cutover window; nothing is pushed. Every code commit subject ends with `(E4c-1 Task N)`.
- **E4c1-R3 `rel_path` is allowed in output. Operator ruling 2026-11-19** (asked, answer: "Allow rel_path"). It is a location, not a reference: G6 says tools never show "an id, a hash or a path for a document reference"; `key` and the grammar forms are the references. Consumers that must name a file need a location after `abs_path` goes. Cost if the spec author later reads G6 as covering `rel_path`: E4c-2 removes it too and consumers find a file by `find` on a key (or the box runner diffs its folder, `VerbRun.before`, `run_verb.rs:47-48`).
- **E4c1-R4 One shape for the new fields, and where they appear.** `rel_path` is **git-root-relative** with forward slashes (no leading `./`); at scope umbrella and all it is relative to the item's own `repo`. `key` is the document's key or JSON `null` when the file name gives none. They appear on derived `get`, derived `find` items and derived `workspace_state_at` items, and on `create` results. **Not** on `state_at` (it already has `key`; a top-level path would move `doc.state_at` on a tracker off `librarian`, a measured regression), **not** on `graph` nodes (E4b2 pins them: whole-array equality, a keyless node has no `key` field), not on event nodes. On the derived path `key` is always emitted in `get`, `find` and `workspace_state_at` (get already emits `null`; `find` stops omitting it: a deliberate presence change). A helper `DocNames { key: Option<String>, rel_path: String }` with `fn new(rel_path: String, key: Option<String>) -> DocNames`, `fn from_row(&query::DocumentRow) -> DocNames` and `fn put(&self, obj: &mut Map<String, Value>)` lives beside `old_id_of_form` in `src/librarian/tools/derived_read.rs`.
- **E4c1-R5 `create` results change, `update` results do not.** `create` gains `rel_path` (git-root-relative, from `tools::root_and_rel_path(&managed_roots(ctx), &full)`, `tools/mod.rs:501`, made `pub(super)`) and `key` = `identity::key::key_of(that path)` (`null` when the key space puts the path outside it; the scanner skips such files). `update` returns `{id, updated, ..}` exactly as today (the worktree case keeps its `abs_path`): an update result names no path so the router keeps sending it to `librarian` (`adapter.rs:750-754`; pinned). Two tests of the lifecycle session pin exact `create` key sets (`create_lifecycle_tests.rs:121` pins `["abs_path","collection","id","key"]`; `:519` pins `["abs_path","id","key"]`): they gain `"rel_path"` in the same commit. If the operator wants a path on `update`, the router needs an exemption for update/state_at results; that is a separate ruling.
- **E4c1-R6 The CLI goes through the dispatcher.** `codescout doc <verb>` calls each tool module directly today, so it runs neither `resolve_doc_refs` nor `name_the_target`; `codescout call doc` runs both. After this plan both doors send the verb through `Artifact::call`, so a key works on every CLI verb. Each verb builds the MCP input shape before the call (Task 3). `via_artifact` neither records usage nor takes the write lock (the door does both, `call.rs:128-151`, `158-171`); the verbs keep their `write_lock::take`. The audit stamp moves into `Artifact::call` (the verbs drop `stamp_audit_verb`), so a refused key leaves no trace, as on MCP. `link` and `augment` results gain `{status:"ok", abs_path}` through `name_the_target`; the human `write_ack` accepts `{status:"ok"}` and keeps printing `ok`. Cost: a verb-specific CLI check could be bypassed by the shared path; Task 3 lists them.
- **E4c1-R7 The CLI reads the derived index.** `open_ctx_with` stops forcing `DerivedSource::Absent` (`src/cli/mod.rs:86`); the pin `open_ctx_yields_absent` becomes `open_ctx_yields_checkout`. The CLI's `current_project` differs from the server's and its `tool_timeout_secs` is the default (60): both stay, are tested, and are written in the manual. A derived read writes `<git root>/.codescout/derived.db` (the operator's 2026-11-18 decision: a read may write it). Other CLI verbs that now reach the derived index: `audit-doc-refs` (through `ensure_default_tracker`, `audit_doc_refs/mod.rs:922`, `:1002`, `:1064`; `refuse_without_old_row` can refuse there) and `doc event list` (it now reads the event sections, E4b2-R5, not catalog events; the goal hook reads these). `doctor`, `backfill-chunks` and `constitution-check` are unaffected (`constitution-check` locks `ctx.catalog` directly). Cost: a hook-run CLI process pays the first build.
- **E4c1-R8 Consumers prefer `rel_path` and `key`, fall back to `abs_path` and `id`.** A consumer reads the new field and falls back to the old one, so it works on both paths and in a project that is not opted in. No consumer drops its fallback in this plan; E4c-2 drops it when it removes the old field. The albert-feedback `relative()` rule "a path outside every root is never returned" (`tests/test_box_albert_feedback_file.py:326-347`) stays; it prefers `rel_path` only for items without `repo`.
- **E4c1-R9 Peers.** The lifecycle session owns the two pinned tests (R5); the box scripts and their tests (`.codescout/scripts/**`, `tests/test_box_*.py`, `tests/cli_box.rs`, `tests/test_py_helper_module.py`) belong to box work (owner unverified); the companion repository is another session's. The controller posts a notice before Task 2 and before Task 5 and does not start a task that edits a peer's file until the notice is out. The plan never edits the companion repository.
- **E4c1-R10 Known bug, not fixed here.** The human `doc find` table is unreachable: `infer_shape` needs `total` (`format.rs:61`) but `find` returns `count` and `items` (`find.rs:1492-1494`), so `format.rs:135` is dead code. The controller files a bug; Task 5 shows `key` in the write ack and the `get` view only.

## Tasks

### Task 1: `DocNames` and the derived readers

**Files:** Modify `src/librarian/tools/derived_read.rs` (add `DocNames`), `get_derived.rs` (~:80-107), `find_derived.rs` (`DerivedFacts`, :37-48: gains `rel_path`), `find.rs` (the derived item builder, ~:1272-1291), `workspace_state_at.rs` (~:483-507). Tests: `find_derived_tests.rs` (`committed_documents_the_old_catalog_lacks_are_listed_with_their_keys`, :216, now expects `key: null`), `get_derived_tests.rs`, `workspace_state_at.rs` `mod tests`. **No change** to `state_at.rs` or `graph.rs`.

**Interfaces:**
- Produces: `pub(crate) struct DocNames { pub key: Option<String>, pub rel_path: String }` with `fn new(rel_path: String, key: Option<String>) -> DocNames`, `fn from_row(row: &query::DocumentRow) -> DocNames`, `fn put(&self, obj: &mut serde_json::Map<String, Value>)` (inserts `"key"` as string or `null`, and `"rel_path"`).
- Consumes: `query::DocumentRow { key: Option<String>, rel_path, .. }` (`derived/query.rs:22-38`); `DerivedFacts` gains `rel_path: String` (at scope umbrella and all it is relative to the item's `repo`); `workspace_state_at` computes `key_of` over the historical path of each item and passes both to `DocNames::new`.

- [ ] **Step 1: Write the failing tests:** `get_derived_shows_key_and_rel_path_for_a_keyed_document`, `get_derived_shows_a_null_key_and_a_rel_path_when_the_name_gives_no_key`, `find_derived_items_always_carry_key_and_rel_path`, `find_derived_item_of_a_document_without_a_key_has_a_null_key`, `find_derived_rel_path_at_scope_umbrella_is_relative_to_the_items_repo`, `workspace_state_at_items_carry_key_and_a_rel_path_of_the_cutoff_tree`, `state_at_and_graph_outputs_are_unchanged` (exact key sets of today; the E4b2 graph pin stays), `the_old_catalog_read_paths_gain_no_new_field` (get, find and workspace_state_at on a project that is not opted in: the exact key sets of today).
- [ ] **Step 2: Run them; expected FAIL** (missing keys) for all but the last two.
- [ ] **Step 3: Implement `DocNames` and call `put` in the three derived item builders.** `find` stops omitting `key`.
- [ ] **Step 4: Run the targeted groups** (`get_derived`, `find_derived`, `workspace_state_at`, `state_at`, `graph`), `cargo test --test result_caps`, and the routing pins from Global Constraints. Mutations (show red, then revert): `put` skips `rel_path`; `find` omits a `None` key; `rel_path` at umbrella scope is relative to the session's root.
- [ ] **Step 5: Commit** `feat(identity): derived get, find and workspace_state_at show key and rel_path (E4c-1 Task 1)`.

### Task 2: `create` results and the routed writes

**Files:** Modify `src/librarian/tools/create.rs` (`write_new`, ~:732; base resolution :420-457), `create_lifecycle.rs` (~:265-268, :481-483), `tools/mod.rs` (`root_and_rel_path` to `pub(super)`, :501), `artifact.rs` (`name_the_target`, ~:218-250), `create_lifecycle_tests.rs` (:121 and :519 pins). **No change** to `update.rs`.

**Interfaces:**
- Consumes: `tools::root_and_rel_path(&managed_roots(ctx), &full) -> (root, git-root-relative path)`; `identity::key::key_of(&str) -> Option<String>` (`identity/key.rs:127`, the function the scanner uses, `derived/build.rs:1055`).
- Produces: `create` results `{id, abs_path, rel_path, key?}` where `key` is present when the key space gives one (lifecycle entry and collection creates already carry `key`; they gain `rel_path`); `name_the_target` adds `rel_path` beside the `abs_path` it adds today.

- [ ] **Step 1: Write the failing tests:** `create_result_carries_rel_path_and_a_key_when_the_name_gives_one`, `create_result_of_a_file_without_a_key_has_no_key_and_has_rel_path`, `create_in_a_subproject_reports_the_git_root_relative_path` (a project below the git root: the path and key are git-root-relative, a folder-index `README.md` at the project base gets the right key), `create_outside_the_key_space_reports_no_key`, `create_in_a_worktree_session_reports_the_worktree_relative_path`, `name_the_target_adds_rel_path_beside_abs_path`, `update_results_are_unchanged` (exact keys, plain and worktree), `the_guide_router_routes_on_rel_path_alone` (**regression pin, expected PASS before and after**: the router already reads `rel_path`, `librarian_response.rs:44-49`), and update the two pinned lifecycle tests to expect `rel_path`.
- [ ] **Step 2: Run them; expected FAIL** for the `create` and `name_the_target` tests.
- [ ] **Step 3: Implement.** `key` comes from `key_of` over the git-root-relative path, never from a second copy of the grammar.
- [ ] **Step 4: Run** `create`, `create_lifecycle`, `update`, `artifact`, `librarian_response` groups, `result_caps`, and the routing pins (Global Constraints) plus `server::tests::a_p50_session_stays_under_the_committed_emission_byte_ceiling` (`server.rs:19025`). Mutations: `create` uses the project base instead of the git root; `name_the_target` omits `rel_path`.
- [ ] **Step 5: Commit** `feat(identity): create results and routed writes carry rel_path (E4c-1 Task 2)`. The controller posts the peer notice (R9) before dispatch.

### Task 3: The CLI goes through the dispatcher

**Files:** Modify `src/cli/doc.rs` (`run_find`, `run_get`, `run_graph`, `run_state_at`, `create_call`, `update_call`, `move_call`, `link_call`; the six audit-stamp tests :787-833), `src/cli/doc_event.rs` (:50-55, :69, :120-171, :186), `doc_augment.rs` (:79-109, :131, :174-188), `doc_refresh.rs` (:60, :81), `src/cli/format.rs` (`write_ack`, :30, :106-114). Tests in `tests/cli_doc.rs` and `src/cli/*`.

**Interfaces:**
- Consumes: `Artifact::call(ctx, input)` (`artifact.rs:544-594`): `refuse_dry_run`, `resolve_doc_refs`, the audit stamp, the dispatch, then `name_the_target`; it does no schema validation, so each verb must send the shape the action expects.
- Produces: `async fn via_artifact(ctx: &ToolContext, action: &str, input: Value) -> Result<Value>` in `src/cli/doc.rs`; each verb builds the MCP shape before calling it:
  - `event create` → `{id, event:{kind, payload, author, anchor_commit, head_commit, parent_event_id, resolves_intent_event_id, also_mutates, source}}` (`flatten_event_args`, `artifact.rs:10-28`; `event_create::Args` is `deny_unknown_fields`);
  - `augment` → `{id, merge?, augment:{prompt, params, params_schema, render_template, append_mode, history_cap}}` (`flatten_augment_args`, `artifact.rs:35-56`);
  - `event list` → `{id, kinds, since, until, limit}` (key resolution reads `id` only, `key_fields`, `doc_ref.rs:49-57`); `refresh gather` → `{id}`; `list-stale` as today.
  `stamp_audit_verb` leaves the `*_call` seams (`Artifact::call` stamps).

- [ ] **Step 1: Write the failing tests:** `doc_get_by_key_works_through_the_cli`, `doc_update_by_key_works_through_the_cli` (today refused), `doc_move_link_augment_event_create_and_event_list_accept_a_key`, `doc_event_create_and_augment_send_the_mcp_shape`, `a_shared_key_is_refused_by_the_cli_naming_both_holders`, `a_refused_key_leaves_no_audit_stamp_on_the_cli`, `doc_link_and_augment_print_ok_in_human_mode_and_json_shows_the_landed_path`, `doc_and_call_doc_give_the_same_key_set_and_values_for_get_and_find` (create and update compare key sets only; ids and paths differ per call), `codescout_doc_flags_and_errors_are_unchanged` (argument errors and `--semantic` without an embedder keep their text, `doc.rs:150-169`), `input_that_is_neither_hex_nor_a_key_is_refused_with_the_resolve_text` (`doc event list --id x`).
- [ ] **Step 2: Run them; expected FAIL** for the key, shape, stamp and ok tests.
- [ ] **Step 3: Implement `via_artifact` and switch the verbs.** Rewrite the six stamp tests (`create_stamps_…`, `update_stamps_…`, `move_stamps_…`, `link_stamps_the_same_audit_verb_as_the_mcp_path`, `cli_path_stamps_the_same_audit_verb_as_the_mcp_path`, `event_create_stamps_the_same_audit_verb_as_the_mcp_path`) to pass a 16-hex id (so `resolve_doc_refs` returns it without a lookup). `write_ack` accepts `{status:"ok"}`. `doctor`, `audit-doc-refs` and `backfill-chunks` stay as they are (not doc actions).
- [ ] **Step 4: Run** `cli_doc`, `cli_call`, `cli_write_lock`, `cli_box` test binaries (one filter per cargo run), the `src/cli` unit groups and the routing pins; existing CLI tests pass unchanged except those that asserted the old direct path or the old stamp placement. Mutation: a verb that bypasses `via_artifact`; a verb that stamps before resolving.
- [ ] **Step 5: Commit** `feat(identity): codescout doc runs through the dispatcher, so keys work on every verb (E4c-1 Task 3)`.

### Task 4: The CLI reads the derived index

**Files:** Modify `src/cli/mod.rs` (`open_ctx_with`, :79-88) and its tests (`open_ctx_yields_absent`, ~:144-180); `src/cli/call.rs` if the door sets the source itself. Tests in `tests/cli_doc.rs` with an opted-in fixture repository.

**Interfaces:**
- Consumes: `build_tool_context_with` (`src/librarian/mod.rs:406-570`) which already sets `derived: DerivedSource::Checkout`; `derived_checkout` (`tools/mod.rs:174-184`).
- Produces: `open_ctx_with` keeps the context's `derived` as built; `open_ctx_yields_checkout` replaces the pin.

- [ ] **Step 1: Write the failing tests:** `open_ctx_yields_checkout`, `cli_get_and_find_read_the_derived_index_in_an_opted_in_repository` (the answer has `key`, and `derived.db` exists afterwards), `cli_in_a_repository_that_is_not_opted_in_reads_the_old_catalog_and_creates_no_derived_db`, `cli_in_a_subdirectory_scopes_find_to_the_subdirectory`, `cli_in_a_linked_worktree_gives_the_ids_the_server_context_gives` (assert equality with the ids from `build_tool_context_with` on the same environment, not a hand-written expectation), `cli_with_project_naming_another_repository_reads_that_repository`, `cli_first_read_of_an_opted_in_repository_builds_the_index_and_says_nothing_extra` (no stderr noise), `cli_audit_doc_refs_on_an_opted_in_repository_finds_its_tracker`, `cli_event_list_on_an_opted_in_repository_lists_dual_written_notes`.
- [ ] **Step 2: Run; expected FAIL.**
- [ ] **Step 3: Implement** (one deleted override and the pin rewritten).
- [ ] **Step 4: Run** `src/cli` groups, `cli_doc`, `cli_call`, the adapter group `derive_ctx_carries_the_boot_contexts_derived_source` and the routing pins. **Measure** (printed, soft targets, on a `/dev/shm` clone of the branch tip): process time of `codescout doc get <key>` and `codescout doc find --limit 5` with a current index, after one edit, and cold (no `derived.db`); the same calls on the old catalog; and one box verb (create, then find, then update: three `codescout call` processes, each refreshing about 1.8 s after an edit, E4a state doc :37). Record all in the task report and in `docs/PROBES.md` (instrument row; blind spots: warm cache, no load, this repository's shape).
- [ ] **Step 5: Commit** `feat(identity): the CLI reads the derived index like the server (E4c-1 Task 4)`.

### Task 5: In-repo consumers move to `rel_path` and `key`

**Files:** Modify `src/cli/py/codescout.py` (`_record_created`, :128-141; docstring :6), `.codescout/scripts/albert-feedback/file.py` (:118-131), `.codescout/scripts/horizon/add.py` (:62, :72), `.codescout/scripts/residuals/add.py` (:62, :72), `src/cli/format.rs` (show `key` in the write ack and the `get` view; the `find` table at :135 is unreachable, R10). Tests: `tests/cli_box.rs` (:267, :381-382), `tests/test_py_helper_module.py` (:375), `tests/test_box_albert_feedback_file.py`, `tests/test_box_horizon_add.py`, `tests/test_box_residuals_add.py`.

**Interfaces:**
- Consumes: Task 2's `rel_path` on `create` results and Task 1's `rel_path` and `key` on derived `find` items.
- Produces: readers that take `rel_path` first and fall back to `abs_path` (then `id`), per R8.

- [ ] **Step 1: Write the failing tests:** `box_record_created_uses_rel_path_when_the_result_has_no_abs_path` (a stub create result with `rel_path` only commits the file), `box_record_created_falls_back_to_abs_path`, `box_scripts_find_by_rel_path_and_by_key`, `box_scripts_survive_a_null_key`, `albert_feedback_relative_never_returns_a_path_outside_every_root` (existing pin stays green), `human_output_shows_the_key_in_the_write_ack_and_get_view`.
- [ ] **Step 2: Run; expected FAIL** for all but the pin.
- [ ] **Step 3: Implement.** `_record_created` appends a repo-relative path from `rel_path`, else strips the repo root from `abs_path` as today.
- [ ] **Step 4: Run** the Python tests (`python3 scripts/python-tests.py` or the narrow files) and `cli_box`; mutation: `_record_created` reads only `abs_path` (the stub test goes red).
- [ ] **Step 5: Commit** `feat(identity): box verbs and the human CLI output use rel_path and key (E4c-1 Task 5)`. The controller posts the peer notice (R9) before dispatch.

### Task 6: Guide, manual, gate

**Files:** Modify `src/prompts/guides/librarian.md:20` (make the sentence true: "`get` and `find` show it as `key`"; § Artifact Model serves `doc.get` and `doc.create`), `src/prompts/guides/scripting.md:15` and `:18` (the `find` item fields and `d["id"]`), `src/prompts/guide_index.rs:1065` and fixture :1087-1088 only if the text still disagrees after Task 1, `docs/manual/src/concepts/artifact-cutover.md` (a section "The CLI and `rel_path`": the CLI reads the derived index; its `current_project` and timeout differences; the first-build cost; keys work on every verb; `rel_path` and `key` where they appear; `update`, `state_at` and `graph` unchanged; `id` and `abs_path` remain until the cutover window), `docs/PROBES.md`.

- [ ] **Step 1: Verify each guide and manual sentence against the code** before writing it (grep for the exact field and function names).
- [ ] **Step 2: Gate** on the untouched, committed tree: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` → FMT, CLIPPY, LEAN, DEFAULT and Python 0 (RAM tier: if "No space left on device", rerun with `CODESCOUT_GATE_RAM_SLOTS=0`). Also run once: `server::tests::tool_surface_under_budget`, `server::tests::a_p50_session_stays_under_the_committed_emission_byte_ceiling` (margin 9 B when last measured 2026-10-18; Task 6 edits a guide section), `cargo test --test result_caps`, `tests/manual_toc.rs`, `tests/doc_tool_refs.rs`, `tests/inline_gates.rs`, the `src/prompts/mod.rs` prompt tests.
- [ ] **Step 3: Commit** `docs(identity): guide, manual and probes for E4c-1 (E4c-1 Task 6)`.

## After the last task (controller)

Whole-branch review (Opus), one fix wave, scoped re-review (SDD skill). File the `doc find` human-table bug (R10). Landing at the operator's word: merge `experiments` into the branch, gate that exact commit, `git fetch . <sha>:integration/identity-e4-e8-20261117`, `scripts/worktree-remove.sh` (a language-server mux or stray runtime files may hold the worktree: look before deleting), `git branch -D` after `merge-base --is-ancestor`. State doc `docs/research/<date>-artifact-identity-plan-e4c1-execution-state.md`, memory `artifact-identity-state`.

## Open for the operator

- **E4c1-R7:** the CLI reads (and builds) `derived.db`. A goal-stop hook calls `codescout doc find` on every Stop; on an opted-in checkout with no index the first call takes 5 to 18 s. The companion repository's hook timeout is not checked here.
- **E4c1-R5:** `update` results stay pathless to keep the anti-wipe guide routing. Say if `update` should carry a path (needs a router exemption).
- **E4c1-R6:** `codescout doc link` and `doc augment` print `ok` in human mode as before; their JSON now shows `{status:"ok", abs_path}`.
- **E4c-2 (the contract):** timing and ownership. It removes `id`, `abs_path` and the other hex-id fields at the cutover window, with the companion repository (`goal-stop-hook`, `constitution-guard`, the reconnaissance recipe, sdd), `constitution_check`, `goal_aggregation`, `file-provenance.py`, the `append_entry` entry-token decision and the guide router, in lockstep.
- **Peers:** the lifecycle session (two pinned tests), box work (scripts and tests), the companion repository's session. They get notices, not approvals.
- **Old-path `reindex` refusals** stay until E8 deletes the old catalog (the remedy is true while it exists); the E3 duty to reword them moves there.
