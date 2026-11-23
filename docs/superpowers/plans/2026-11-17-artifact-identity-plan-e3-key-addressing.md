---
id: '4977b4449ac88981'
kind: plan
status: draft
title: 'Artifact identity Plan E3: key addressing, additive'
tags:
- artifact-identity
- plan-e
- key-addressing
topic: artifact-identity
---

# Artifact identity Plan E3: key addressing, additive Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every `doc` action that takes `id`, `src_id` or `dst_id` also accepts a document key (`conventions`) or its grammar form (`[[conventions]]`); a 16-hex id keeps working, and every response is byte-identical to the response for the hex id.

**Architecture:** One resolver turns a key into the artifact id the old catalog holds. It is the exact inverse of `cite_text::grammar_form_of` (id to key) and uses the same collision rule: the catalog's rows under the repository root (`population_of`) checked by `identity::gate::check_tree`. `Artifact::call` rewrites the three arguments in place before `write_target_id` and before any verb runs, so the verbs never see a key. Nothing reads `derived.db`: the E1-R9 tripwire forbids a server read until E4, and no checkout has the file before a cutover build (session log F-34).

**Tech Stack:** Rust, rusqlite (old catalog), `serde_json::Value` arguments, `librarian::identity::{key, grammar, gate, key_space, repo_name}`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ Identity: the key, § The citation grammar). Scope source: `docs/research/2026-11-15-artifact-identity-plan-e-scout.md` § E3 and § (e) rulings Q4, Q7. Recon: `docs/trackers/artifact-identity-session-log.md` F-34 (no derived-index read), F-35 (the worktree overlay).

## Global Constraints

- The key is the lowercase filename stem matching `[a-z0-9]+(-[a-z0-9]+)*`; a folder index (`readme.md`, any case) takes its folder's name; a key of exactly 16 hex characters is refused. Use `identity::key::key_of` and `Key::parse`; never re-implement the rule.
- A 16-hex input (`identity::repo_name::is_hex16`) passes through unchanged and the resolver reads no catalog row for it (Q7: hex accepted from E3 to E8).
- Paths are not part of the grammar: `docs/x.md` as an `id` is refused, not resolved.
- `[[repo/key]]` resolves only when `repo` is this repository's committed name (`repo_name::read`); across repositories the grammar is report-only.
- A refusal names its scope (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`): "no catalogued document of this repository has the key …", never a bare "not found". It never prints an absolute path or a row id (same rule as `grammar_form_of`).
- Refusals are input-driven, so they are recoverable errors (the `refused` constructor in `cite_text.rs`), never `anyhow::bail!`. See `get_guide("error-handling")`.
- Output unchanged (operator, 2026-11-17): no lint note for a hex input in E3; that note moves to E4, where output shows keys.
- CLI unchanged (operator, 2026-11-17): `src/cli/doc.rs` calls the verbs directly and stays hex-only until E4.
- Q4: E3 may reach `experiments`. No production file outside `src/cli/cutover.rs` and `src/librarian/derived/schema.rs` may name `derived_catalog_in` or `DERIVED_CATALOG_REL` (`tests/inline_gates.rs` `only_the_cutover_uses_the_checkouts_catalog_path` stays unedited and green).
- `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`) is 57_664 with headroom 0. Every description edit is shorter or equal; when it is shorter, lower the constant to the measured total with a dated "Lowered" paragraph in the style of the existing ones.
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on an untouched tree (session log F-16; bug `3c5fa35d9d2754a7`).

## Review Focus

1. **A session in a linked worktree.** The key must address the session's view: the shadow after a fork, a worktree-only document, the main row before any fork (session log F-35). Pinned by Task 1's three worktree tests and Task 2 test `a_key_in_a_worktree_session_resolves_to_the_id_find_returns_there`.
2. **A file on disk that the catalog has not indexed** (pulled, not reindexed). The refusal must say the catalog of this repository holds no document with that key, and name `librarian(action="reindex")` and the hex id as remedies, not claim the file does not exist. Pinned by Task 1 test `an_uncatalogued_key_is_refused_naming_the_catalog_as_the_scope`.
3. **Case and spacing.** `Conventions`, `CLAUDE` and ` [[ conventions ]] ` are common agent inputs. Uppercase is refused with the lowercase key named in the message (the key rule never lowercases input); outer whitespace and whitespace inside `[[…]]` are trimmed. Pinned by Task 2 tests `an_uppercase_key_is_refused_naming_the_lowercase_key` and `outer_and_inner_whitespace_is_trimmed`.
4. **A collision the catalog has and the tree may not** (the accepted cost recorded on `grammar_form_of`). The refusal names every holder by repo-relative path and names the hex id as the way through. Pinned by Task 1 test `a_shared_key_is_refused_naming_every_holder_and_the_hex_remedy`.
5. **A refused key leaves no trace.** No file byte, catalog row or audit verb changes when resolution fails on a write action. Pinned by Task 2 test `a_refused_key_on_a_write_changes_nothing`.

---

### Task 1: The inverse of `grammar_form_of`: key to artifact id

**Files:**
- Modify: `src/librarian/catalog/cite_text.rs` (new function beside `grammar_form_of`; tests in its `tests` module, reusing `git_root`, `row`, `at`)

**Interfaces:**
- Consumes: `population_of`, `scope_of`, `refused`, `unreadable` (private, same file); `identity::{key::key_of, key_space, repo_name, gate::{check_tree, GateProblem}, grammar::Reference}`.
- Produces: `pub(crate) fn document_id_of(conn: &rusqlite::Connection, main_root: &Path, worktree_root: Option<&Path>, reference: &Reference) -> Result<String>`. It takes `Reference::File` only; any other variant is an internal error (Task 2 filters them). `worktree_root` is the session's linked-worktree root, or `None` in a plain session. The population is the session's view (session log F-35): the rows under `main_root` (as `population_of` reads them) overlaid by the rows under `worktree_root`, keyed by repo-relative path; for one path the worktree row wins, and the two rows of one path are one document, not a collision. Key space and repo name are read from `worktree_root.unwrap_or(main_root)`.

- [ ] **Step 1: Write the failing tests** (each builds rows with `row(&cat, id, &at(&root, rel), None)` under `git_root(tmp, "mine")`):
  - `a_unique_key_resolves_to_its_row_id`: rows `docs/conventions.md` = `id-conv` and `docs/other.md`; `[[conventions]]` gives `"id-conv"`.
  - `a_folder_index_resolves_under_its_folders_key`: `docs/trackers/streams/readme.md` = `id-streams`; key `streams` gives `"id-streams"`; `README.md` (upper case) behaves the same.
  - `a_shared_key_is_refused_naming_every_holder_and_the_hex_remedy`: `docs/a/notes.md` and `docs/b/notes.md`; message contains both rel paths and `16-hex`, and not `root.display()`.
  - `an_uncatalogued_key_is_refused_naming_the_catalog_as_the_scope`: write `docs/ghost.md` on disk with no row; message contains `ghost`, `catalog`, `reindex`, and not the absolute path.
  - `a_row_marked_missing_is_not_resolved`: a row with `missing_since` set is refused like an uncatalogued key.
  - `a_worktree_copy_is_not_a_collision`: rows `docs/plan.md` and `.worktrees/w/docs/plan.md` (no `.git` under `w`); `plan` gives the main row's id.
  - `a_document_outside_the_key_space_is_refused_by_name`: commit a key-space file excluding `contrib/**` (see `key_space::load` for its file and syntax); row `contrib/notes.md`; message says it lies outside the key space.
  - `the_own_repo_qualifier_resolves_and_another_is_refused`: write `.codescout/repo.toml` with `name = "mine"`; `[[mine/conventions]]` resolves; `[[other/conventions]]` is refused with text saying across repositories a citation is report-only.
  - `resolution_inverts_grammar_form_of`: for every row of a five-document fixture with unique keys, `document_id_of(parse(grammar_form_of(id)))` returns `id`.
  - `a_worktree_row_wins_over_its_main_twin`: main row `docs/plan.md` = `id-main`; `linked_worktree(tmp, &main, "wt")` (the existing helper) with row `wt/docs/plan.md` = `id-shadow`; with `worktree_root = Some(wt)`, `plan` gives `"id-shadow"`; with `None`, `"id-main"`.
  - `a_worktree_only_document_resolves`: a row only under the worktree root resolves with `Some(wt)` and is refused with `None`.
  - `a_worktree_twin_is_not_a_collision_but_a_second_path_is`: main `docs/a/notes.md` plus its worktree twin resolves; adding worktree row `docs/b/notes.md` makes `notes` a collision naming both repo-relative paths.

- [ ] **Step 2: Run them and see them fail**

Run: `scripts/with-slot.sh cargo test --lib catalog::cite_text::tests -- --nocapture`
Expected: compile error, `document_id_of` not found.

- [ ] **Step 3: Implement `document_id_of`**

Load `key_space` and `repo_name` of `repo_root` as `grammar_form_of` does. Walk `population_of`'s rows (call it with an empty target, or factor the query so no phantom path is added); for each `Scope::Inside(rel)`, keep the rels whose `key_of(rel)` equals the key. Then decide in this order: none → uncatalogued refusal (if a rel with that key is outside the key space, the key-space refusal instead); a `check_tree` `DuplicateKey` holding the key → collision refusal with `problem.render()` plus the hex remedy; exactly one → `SELECT id FROM artifact WHERE abs_path = ?` for it. The SQL text and the abs-path join must match `population_of`'s spelling rules (`a//b`).

- [ ] **Step 4: Run them and see them pass** (same command). Expected: 12 passed.

- [ ] **Step 5: Commit**

```bash
git add src/librarian/catalog/cite_text.rs
git commit -m "feat(librarian): document_id_of resolves a key to its catalog id, the inverse of grammar_form_of (E3)"
```

### Task 2: `doc` accepts a key for `id`, `src_id` and `dst_id`

**Files:**
- Create: `src/librarian/tools/doc_ref.rs` (and `mod doc_ref;` in `src/librarian/tools/mod.rs`)
- Modify: `src/librarian/tools/artifact.rs` (`impl Tool for Artifact/call`)
- Test: `src/librarian/tools/doc_ref.rs` (`#[cfg(test)] mod tests`), tool-level tests through `Artifact::call` with `TestToolContextBuilder`

**Interfaces:**
- Consumes: Task 1 `document_id_of`; `identity::grammar::parse_target`; `identity::repo_name::is_hex16`; `ToolContext::{catalog, current_project}`.
- Produces: `pub(crate) fn key_fields(action: &str) -> &'static [&'static str]` (the top-level arguments that take a key: `id` for the actions the schema's `id` description lists, `src_id` and `dst_id` for `link`, none otherwise) and `pub(crate) fn resolve_doc_refs(ctx: &ToolContext, args: &mut Value) -> Result<()>`. E4 calls the latter from `src/cli/doc.rs`.

Rules of `resolve_doc_refs`, for each field present as a non-empty string (a missing field, a non-string and `""` are left for the verb's own error):
1. Trim outer ASCII whitespace. 16-hex → write back the trimmed value, read nothing.
2. Strip one `[[` … `]]` pair if present; `parse_target` the rest.
3. `File` → in a plain session (`main_root` is `None`) `document_id_of(conn, git_root, None, r)`; in a linked-worktree session `document_id_of(conn, main_root, Some(git_root), r)`. A main id that the write then targets is forked by `resolve_write_target` exactly as a hex main id is; a shadow id passes through it unchanged.
4. `Entry { key, token }` → refuse: it names entry `TOKEN` of `[[key]]`; pass `id="[[key]]"` (and `entry_id="TOKEN"` for `update_entry`).
5. `Malformed` or `Bare` → refuse: name the field, say the value is neither a key nor a 16-hex id, that paths are not accepted, and that `doc(action="find", rel_path=…)` returns the id. When the input lowercased is a valid key, name that key.
6. No `current_project` → refuse: no active project, so no repository to resolve a key in; pass the 16-hex id or activate the project.

Hold the catalog lock only inside the resolver and release it before the verb runs.

- [ ] **Step 1: Write the failing tests**
  - Unit: `hex_passes_through_without_a_catalog_read` (catalog with no rows; a hex `id` comes back unchanged), `a_bare_key_and_its_grammar_form_resolve_alike`, `an_entry_reference_is_refused_naming_entry_id`, `a_path_is_refused_naming_find`, `an_uppercase_key_is_refused_naming_the_lowercase_key` (`Conventions` → message contains `conventions`), `outer_and_inner_whitespace_is_trimmed` (` [[ conventions ]] `), `no_active_project_refuses_a_key_and_passes_hex`, `missing_and_non_string_fields_are_left_alone` (`id: 7` and no `id` reach the verb's error unchanged).
  - Tool level, through `Artifact::call`: `get_by_key_equals_get_by_hex` (whole JSON equal), `link_by_keys_equals_link_by_hex` (two fixtures, compare file bytes and catalog link rows), `update_by_key_writes_the_same_file_as_by_hex`, `event_create_and_event_list_accept_a_key`, `a_refused_key_on_a_write_changes_nothing` (`update` with an unknown key: file bytes, `artifact` rows and the audit verb of the call unchanged — run `resolve_doc_refs` before `set_audit_verb`, or show the verb is not stamped on a refused call), `a_key_in_a_worktree_session_resolves_to_the_id_find_returns_there` (linked-worktree fixture with `with_current_project`, `main_root` set: before any write, `doc(find, rel_path=…)` and the key give the main id; after one `update` by key, which forks, `find` lists the shadow id and the key now gives that same shadow id; a `doc(create)` in the session is found by its key).

- [ ] **Step 2: Run them and see them fail**

Run: `scripts/with-slot.sh cargo test --lib -- librarian::tools::doc_ref librarian::tools::artifact`
Expected: compile error, module `doc_ref` not found.

- [ ] **Step 3: Implement `resolve_doc_refs` in `doc_ref.rs` and call it in `Artifact::call`** right after `refuse_dry_run` and before `set_audit_verb` and `write_target_id`, on a mutable copy of `args`.

- [ ] **Step 4: Run them and see them pass** (same command), then the whole librarian suite: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features -E 'test(/librarian/)'`. Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add src/librarian/tools/doc_ref.rs src/librarian/tools/mod.rs src/librarian/tools/artifact.rs
git commit -m "feat(doc): id, src_id and dst_id accept a key or [[key]]; hex ids unchanged (E3)"
```

### Task 3: Say it on the surface the agent reads

**Files:**
- Modify: `src/librarian/tools/artifact.rs` (`input_schema`: `id`, `src_id`, `dst_id` descriptions)
- Modify: `src/server.rs` (`TOOL_SURFACE_CHAR_BUDGET` and its doc comment)
- Modify: `src/prompts/guides/librarian.md` (the `id` row of the field table)

**Interfaces:**
- Consumes: Task 2 behaviour.
- Produces: nothing code depends on.

- [ ] **Step 1: Write the failing test** `doc_schema_names_the_key_forms` (next to the existing `Artifact` schema tests): the `id` description contains `[[key]]` and `16-hex`; the `src_id` and `dst_id` descriptions contain `key`.

- [ ] **Step 2: Run it and see it fail.** `scripts/with-slot.sh cargo test --lib doc_schema_names_the_key_forms`

- [ ] **Step 3: Rewrite the three descriptions.** Keep the action list of `id` unchanged; replace `document id (16-hex). No path form: find(rel_path=…) returns it.` with text no longer than it that names `key`, `[[key]]` and `16-hex id` and keeps "no path form". `src_id` / `dst_id`: `link: source key or id` / `link: destination key or id`. In `librarian.md` change the `id` row to say a key or `[[key]]` is accepted as input and the id is still auto-assigned and re-minted by `move`. The guide is `include_str!`'d and served by section, so keep the row no longer than it is (the section byte cap `MAX_DECLARED_SECTION_BYTES`, `src/prompts/guide_index.rs`), with no history words (README rule 9) and nothing repo-specific (rule 10). A guide edit does not touch `source.md`, so `ONBOARDING_VERSION` stays (README § Versioning).

- [ ] **Step 4: Measure and lower the budget.** Run `scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`; set `TOOL_SURFACE_CHAR_BUDGET` to the printed TOTAL and add a "Lowered 2026-11-17, 57_664 → N (−d), returning bytes" paragraph naming the `doc` row's change. Then run `tool_surface_under_budget`, the guide tests and the prompt-surface tests (`scripts/with-slot.sh cargo test --lib -- prompts server::tests::every_guide_topic`). Expected: pass.

- [ ] **Step 5: Commit**

```bash
git add src/librarian/tools/artifact.rs src/server.rs src/prompts/guides/librarian.md
git commit -m "docs(doc): the id, src_id and dst_id descriptions name the key forms; tool-surface budget lowered (E3)"
```

### Task 4: Gate and the Q4 check

- [ ] **Step 1: Q4 check.** `git diff experiments...HEAD --name-only` lists no file under `src/librarian/derived/` or `src/cli/`; `grep -rn "derived_catalog_in\|DERIVED_CATALOG_REL" src` shows only the two allowed files. `tests/inline_gates.rs` is not in the diff.
- [ ] **Step 2: Gate** on the untouched tree, in the background: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`. Expected: every lane 0. A red lane is reported with its test names; a red that also fails on the plain `experiments` tip is reported as such, never waved through.
- [ ] **Step 3: Record.** Write `docs/research/2026-11-17-artifact-identity-plan-e3-execution-state.md` (what landed, rulings, gate numbers, budget before and after, open items for E4: CLI resolution, the hex lint note) and update codescout memory `artifact-identity-state`. Landing on `experiments` follows the route in that memory and waits for the operator's word.
