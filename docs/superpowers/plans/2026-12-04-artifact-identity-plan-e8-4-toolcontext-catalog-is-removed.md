# `ToolContext.catalog` is removed (E8-4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the field `catalog` of `ToolContext` and the startup open of the machine catalog, so that no live code holds an old-catalog connection.

**Architecture:** A compile scout (rename the field, run `cargo check`) shows that live code has exactly one reader of the field: `doctor fix=export_augmentations` (`doctor.rs:1188`, kept by ruling R2). The other three non-test errors are the field itself, its constructor in `build_tool_context_with` (`librarian/mod.rs:491`) and the copy in `adapter.rs:566`. All other users (205 `E0609` and 3 `E0560` errors in the `lib test` target, about 30 files) are tests and fixtures. So the order is: give the export its own read-only path (T1), delete the old-row code and fixtures that only tests drive (T2), settle the tests per file (T3, T4), then drop the field and the startup open (T5).

**Tech Stack:** Rust, rusqlite, `scripts/gate.sh`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (row E8-4, rulings R1, R2, R3, O1; the E8-5 note on `derived/old_catalog.rs`).

## Global Constraints

- Cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`. Pass `workspace=<path>` on every codescout call.
- A test is deleted only when its purpose died with the old row, not merely its mechanism. The commit message states the choice for each deleted or ported group.
- R1: the workspace config load stays. R2: `doctor fix=export_augmentations` stays and keeps its output shape (`fix`, `mode`, `root`, `exported`, `failed`, `skipped`, `totals`).
- `derived/old_catalog.rs` stays (E8-6 deletes it). `catalog/` stays (E8-5 deletes it); this slice adds no new caller of `Catalog::open*`.
- The guard `the_live_writers_touch_no_old_catalog` and `the_live_code_names_no_audit_trail` stay green. Agent-facing text states the current situation only.
- `TOOL_SURFACE_CHAR_BUDGET` does not change in this slice (no tool text changes).

## Review Focus

- `doctor fix=export_augmentations` on a machine with no catalog file: a refusal that names the missing old catalog; no file is created.
- The same fix against an old catalog held open by another process, or one whose `-wal` file exists: it reads, and never writes to the catalog.
- A server start on a machine with no catalog file: no file appears at `MachinePaths.catalog`.
- The export on an old catalog that lacks the table `artifact_augmentation`: a refusal that names SQLite's reason, not a panic.
- Test count: the lean and default lanes lose only tests named in the commit messages.

## Rulings (to ratify)

- **Ruling A:** the export reads through the shared opener `derived::old_catalog::open_old_for_reading` (also `derive-shadow`'s): read-only when a process holds the file open (`held_open`), immutable otherwise. It never creates, migrates or backs up the file, and never creates a side file beside it. Cost if wrong: an immutable open can read a catalog that another process starts writing mid-transaction, and the answer is then out of date (no live path writes the catalog since E8-1); a catalog with one side file alone, or a non-empty `-journal`, is refused with the recovery instruction; the export checks only what it reads (`artifact` and `artifact_augmentation`, through `connect_old_for_reading`), so a catalog an older build last opened, without the tables only the diff reads (`artifact_chunk`, `entry_cite`, `artifact_link`), still exports. A catalog that lacks a table or column the export reads is refused (or its document reported failed) with SQLite's reason. No command migrates the old catalog: `cutover`, `derive-shadow` and `trackers apply` need every table the diff reads, so the operator runs a pre-E8-4 build once (its server start migrates the file) before using them on such a catalog.
- **Ruling B:** a test whose only claim is "this writer wrote or did not write an old row" is deleted, not ported. Without the field the claim holds by construction. Cost if wrong: a later path that opens a `Catalog` by itself escapes; the writers-boundary guard scans for that.
- **Ruling C:** a server start no longer creates or migrates the machine catalog. Cost if wrong: a machine that never opened the catalog gets no file; the export says there is no old catalog.
- **Ruling D:** `old_row.rs` (719 lines, 235 of them non-test) is deleted. After E8-1 and E8-2 only tests and fixtures call `ensure_old_row`, `refresh_old_row_at`, `row_id_at` and `id_held_elsewhere`. Cost if wrong: none for live behaviour, because the non-test compile has no caller.

---

### Task 1: The export reads the old catalog read-only

**Files:**
- Modify: `src/librarian/tools/mod.rs:103-110` (`ToolContext`: add `old_catalog_path: PathBuf`), `src/librarian/mod.rs:413-500` (`build_tool_context_with` sets it from `paths.catalog`), `src/librarian/adapter.rs:556-575` (`LibToolContext` copy), `src/librarian/tools/doctor.rs:975-1200` (`export_augmentation_sidecars`, `run_fix`), the test builders that list every field of `ToolContext` (the three `E0560` sites in the compile scout)
- Test: `src/librarian/tools/doctor.rs` tests of `fix=export_augmentations`

**Interfaces:**
- Consumes: `derived::old_catalog::open_old_read_only(path: &Path) -> anyhow::Result<OldCatalog>` and `OldCatalog::connection(&self) -> &Connection` (`old_catalog.rs:256, 92`).
- Produces: `ToolContext.old_catalog_path: PathBuf` (the field `catalog` still exists until T5); `fn export_augmentation_sidecars(conn: &rusqlite::Connection, scope_root: &Path, confirm: bool) -> Result<(Vec<Value>, Vec<Value>, Vec<Value>)>`.

- [ ] **Step 1: Write the failing tests** in `doctor.rs`: (a) `export_augmentations_refuses_when_no_old_catalog_exists`: a context whose `old_catalog_path` names a missing file gets a `LibrarianRecoverableError` that says there is no old catalog on this machine, and the file still does not exist after the call; (b) `export_augmentations_reads_the_old_catalog_file`: seed a catalog file through the existing test helper that builds old catalogs (`old_catalog_file` in `src/cli/cutover.rs` tests, or `Catalog::open` in a temp dir), run the fix with `confirm=false` and `true`, expect the existing exported/skipped/failed shape; (c) `export_augmentations_opens_the_catalog_read_only`: after the call the catalog file bytes are unchanged. Expected: FAIL.
- [ ] **Step 2: Implement** `old_catalog_path` in the three places above. In `run_fix`, replace the `ctx.catalog.lock()` block: if the path does not exist, refuse with a recoverable error ("no old catalog at <path>; this fix exports augmentations that only an old catalog holds"); else `open_old_read_only` and pass `old.connection()`. `export_augmentation_sidecars` takes the connection and runs its one existing SQL; a prepare error becomes a refusal with SQLite's reason.
- [ ] **Step 3: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib doctor::`. Expected: PASS.
- [ ] **Step 4: Commit.**

### Task 2: The old-row code and its fixtures are deleted

**Files:**
- Delete: `src/librarian/tools/old_row.rs`; its `mod old_row;` line (`tools/mod.rs:1108`)
- Modify: `src/librarian/tools/testfixture.rs` (delete `catalog_snapshot`, `seed_indexed_rows`, `create_with_old_row`, `SNAPSHOT_TABLES` and their own tests, unless a surviving test still needs one: then keep it and say why), `src/librarian/tools/doc_ref.rs:~708`, `src/librarian/writers_boundary_tests.rs:38-39` (the guard's token list names `ensure_old_row` and `refresh_old_row`: keep the tokens, they now guard against re-introduction; check the file exists-assertion style)
- Test: the tests that call the deleted items (find them with a compile after the deletion)

**Interfaces:**
- Consumes: T1.
- Produces: no item named `ensure_old_row`, `refresh_old_row_at`, `row_id_at`, `OldRowFacts`, `id_held_elsewhere`, `catalog_snapshot`, `seed_indexed_rows` or `create_with_old_row` remains outside the guard's token list.

- [ ] **Step 1: Delete** the module and the fixtures, then run `cargo check --lib --tests --no-default-features --message-format=short`. Each error names a test that drove the old-row code: apply Ruling B (delete) or, when the test's claim is about derived behaviour that happens to assert through the catalog, rewrite its assertion on the derived index. List both groups in the commit message with counts.
- [ ] **Step 2: Run** the lean lane filtered to the touched files. Expected: PASS.
- [ ] **Step 3: Commit.**

### Task 3: The doctor tests are settled

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (70 test errors), `src/librarian/tools/doctor/derived_tests.rs`, `src/librarian/tools/doctor/*.rs` test modules, `src/librarian/tools/audit_doc_refs/mod.rs:2607-2670`, `src/librarian/tools/link_scan/*`

**Interfaces:**
- Consumes: T1, T2.
- Produces: no `ctx.catalog` use in any doctor, `audit_doc_refs` or `link_scan` test.

- [ ] **Step 1:** List the failing sites with `cargo check --lib --tests --no-default-features --message-format=short | grep doctor`. For each test, read it and decide: its check no longer exists in `doctor` (delete); its claim lives in the derived index (rewrite onto `derived_ctx` and `indexed_row`, `testfixture.rs`); or it only seeds an old row to prove the row is ignored (delete, Ruling B). Record the three counts.
- [ ] **Step 2: Run** `cargo test --lib -- doctor audit_doc_refs link_scan`. Expected: PASS, with fewer tests only as listed.
- [ ] **Step 3: Commit.**

### Task 4: The remaining test sites are settled

**Files:**
- Modify: the other files in the compile scout list: `lifecycle_anchors.rs` (8), `link_write_tests.rs` (7), `link_dir_tests.rs` (7), `link_derived_tests.rs` (6), `get_derived_tests.rs` (6), `delete_derived_tests.rs` (6), `params_refusal_tests.rs` (5), `find_derived_tests.rs`, `create_derived_tests.rs`, `append_entry_derived_tests.rs` (4 each), `write_result_derived_tests.rs`, `update_derived_tests.rs`, `reindex_upkeep_tests.rs`, `read_gate_tests.rs`, `event_create_derived_tests.rs` (3 each), `update.rs`, `state_at.rs`, `read_door_tests.rs` (2 each), `src/tools/markdown/tests.rs` (3), `src/memory/intent/boxes.rs:5211`, `src/cli/boxes/door.rs:480`, `src/librarian/tools/reindex_derived.rs:1696-1780` (`store.catalog` OnceLock), `tests/librarian/timemachine_smoke.rs`, and any file the compiler adds after T3

**Interfaces:**
- Consumes: T1-T3.
- Produces: the lib test target and every integration test target compile with the field renamed (the T5 probe).

- [ ] **Step 1:** In a scratch rename (`catalog` to `catalog_scout`, not committed), run `cargo check --workspace --all-targets --no-default-features --message-format=short`; each error is a site. Apply the T3 rule per test. A `create_derived`-style test that asserts "no old row exists after the write" is deleted (Ruling B); name it in the commit message.
- [ ] **Step 2: Run** the lean lane. Expected: PASS.
- [ ] **Step 3: Commit** (one commit per directory is fine).

### Task 5: The field and the startup open go

**Files:**
- Modify: `src/librarian/tools/mod.rs:104` (delete `catalog`), `src/librarian/mod.rs:420-430, 491` (delete the `Catalog::open_with_workspace` call and the `Arc<Mutex<Catalog>>`), `src/librarian/adapter.rs:566`, `src/librarian/catalog/gc.rs:129` (a `catalog: &Arc<Mutex<Catalog>>` parameter: check its callers; delete or leave with a T-E8-5 note if only tests call it), `docs/manual/src/concepts/artifact-cutover.md` and `docs/conventions/cross-machine-catalog-resume.md` where they say a server start opens the catalog, `.codescout/memories/*` where they say so
- Test: new guard `the_tool_context_holds_no_catalog` in `src/librarian/writers_boundary_tests.rs` (the file `src/librarian/tools/mod.rs` has no `Catalog` field and `src/librarian/mod.rs` has no `Catalog::open` call outside `#[cfg(test)]`)

**Interfaces:**
- Consumes: T1-T4.
- Produces: a `ToolContext` with `old_catalog_path` and no connection; `build_tool_context_with` opens no catalog.

- [ ] **Step 1: Write the failing guard** (it fails while the field exists), plus `a_server_start_creates_no_catalog_file`: `build_tool_context_with` with an env whose `machine_paths().catalog` is a fresh temp path; after the call the path does not exist. Expected: FAIL.
- [ ] **Step 2: Delete** the field and the open; fix each compile error without a stub. Run `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` and with `--no-default-features`.
- [ ] **Step 3: Run the gate once:** `TMPDIR=/dev/shm ./scripts/gate.sh`. Expected: exit 0.
- [ ] **Step 4: Commit.** Update the state memory to "E8-4 merged, next E8-5" only after the merge.
