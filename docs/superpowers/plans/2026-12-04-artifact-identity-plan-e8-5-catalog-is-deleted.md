# E8-5: `catalog/` is deleted — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Delete `src/librarian/catalog/` (14,158 lines, with `graft.rs`, `migrate_v6.rs` and `schema.sql`) and everything that still opens an old catalog through it, while `cutover`, `derive-shadow`, `trackers apply` and `doctor fix=export_augmentations` keep reading a real old database by raw SQL (roadmap R4).

**Architecture:** The seven live-code references to `catalog::` move first (T1), with no behaviour change. Then every test that fills an old catalog through `Catalog` moves onto one frozen old-schema fixture, `OldFixture` (T2: cutover and tools tests; T3: doctor tests). Only then the directory goes (T4), with its guards and the dead config keys. T5 is docs, anchors and the gate. Each task leaves a green tree because `catalog/` stays until T4.

**Tech Stack:** Rust, rusqlite (raw SQL only), the box verbs for anchors.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (row E8-5; rulings R1-R4, O1-O3; the E8-5 notes under "Found while executing E8-0"). Read the E8-4 plan too (`2026-12-04-artifact-identity-plan-e8-4-toolcontext-catalog-is-removed.md`, Ruling A and the carried items).

## Global Constraints

- E8-6 deletes `cutover/`, `cli/cutover.rs`, `cli/derive_shadow.rs`, `derived/diff.rs`, `derived/old_catalog.rs`. This slice touches them only to repoint a `catalog::` path or a test fixture.
- No live read path or tool gains a caller of the old catalog. The one reader of an old file stays `derived::old_catalog` (`connect_old_for_reading`, `open_old_for_reading`, `open_old_immutable`).
- `derived/old_catalog.rs::from_connection` keeps its checks. `doctor fix=export_augmentations` keeps its narrow check (E8-4 I1).
- The committed `.codescout/audit/*.jsonl` shards stay (O1). Box entries are history: no entry body is edited because it names a deleted path.
- Agent-facing prompt text states the current situation only, with no history (`src/prompts/README.md`).
- Cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`. The gate is `TMPDIR=/dev/shm ./scripts/gate.sh`, once, at integration. It does not cover the heavy Python suites, server-stack or the ONNX weight tests.
- Test rigor (T2 and T4 reviews of E8-4): a test deleted or trimmed although it still guards live behaviour is an Important finding. Read the doc comment and any `// mutation:` note before deleting. Ruling B says which tests may go.

## Scout facts (measured 2026-12-04 on `experiments` `ab814cd61`; the plan relies on these)

- A scratch deletion of `src/librarian/catalog/` plus `pub mod catalog;` leaves `cargo check --lib --no-default-features` with exactly 7 errors, all `E0433` path errors (rustc stops after resolution, so type errors may follow): `cutover/entries.rs:14`, `cutover/old_rows.rs:16`, `cutover/plan.rs:12`, `cutover/sidecars.rs:12`, `augmentation_sidecar.rs:21` (all `AugmentationRow`; `old_rows.rs` also `row_from_sql`, `AUGMENTATION_COLUMNS`), `derived/old_catalog.rs:415` (`snapshot_catalog`), `tools/doctor.rs:1101` (`augmentation::get_by_conn`).
- Test-side users of the old API (grep, `cfg(test)` code): `tools/doctor.rs` (152 `Catalog::open_in_memory`/`open` sites, 138 `served(`, 135 `seed_ledger(`, 80 `seed_live_bug(`, 18 `seed_bug(`, 14 `seed_declared(`, 8 `seed_artifact(`, 15 `cat.conn` uses); `cutover/plan.rs` (17), `cutover/testkit.rs` (15), `cutover/old_rows.rs` (7), `cutover/rewrite.rs` (3); `tools/find_derived_tests.rs` (6), `tools/link_dir_tests.rs` (4), `tools/link_write_tests.rs` (4), `tools/read_door_tests.rs:928` (`ChunkGrain`), `tools/testfixture.rs:244` (`old_catalog_seeded`), `cli/cutover.rs:975`, `tests/cli_cutover.rs` (7), `tests/cli_doc.rs:738-751` (`seeded_note`).
- The old-API calls the tests make are few: `artifact::{upsert, upsert_and_mint_slug, ensure_slug, get}`, `augmentation::{upsert, get}`, `events::{insert, insert_with}`, `links::insert`, `observations::insert`, `entry_cite::insert_with`, `sources::upsert`, `event_edges::insert_many`, `Catalog::{open_in_memory, open}`, `snapshot_catalog`.
- `AugmentationSidecar::from_row` is called only by `cutover/sidecars.rs` and `doctor.rs:1123`; `drifting_fields` only by `cutover/sidecars.rs`. The live users of `augmentation_sidecar.rs` (`derived/build.rs`, `append_entry.rs`, `text/rekey.rs`, `text/event_text.rs`) use none of the row bridge.
- `ChunkGrain` has one reader outside `catalog/`: a probe table in `tools/read_door_tests.rs:926-930` for the dead key `[librarian] chunk_grain`. `ignored_paths.force_include` is parsed in `config/project.rs:191-231` and read by nothing live. `ProjectSection` and `EmbeddingsSection` carry no `deny_unknown_fields` (`config/project.rs:1549-1578`).
- 144 files outside `docs/superpowers` and archives name `librarian/catalog`; almost all are box entries (history).

## Rulings

- **Ruling A (where the survivors go).** `AugmentationRow`, `AUGMENTATION_COLUMNS`, `row_from_sql` and `get_by_conn` move to `cutover/old_rows.rs`, the module that already holds the raw-SQL readers (roadmap R4). `AugmentationSidecar::from_row`, `AugmentationSidecar::to_row` (if any caller remains) and `drifting_fields` become free functions in `cutover/sidecars.rs`, so the live `augmentation_sidecar.rs` names no old-row type. `snapshot_catalog` moves into `derived/old_catalog.rs` next to its only caller. All of it dies in E8-6. Cost if wrong: `doctor` imports from `cutover` until E8-6.
- **Ruling B (what may be deleted).** A test inside `catalog/` goes with the module unless it tests a moved item (`row_from_sql`, `snapshot_catalog`): those tests move with the item. A test outside `catalog/` whose ONLY claim is that a writer wrote or read an old row goes. A test that compares the derived engine with the old SQL engine keeps its derived half with literal expectations: `find_derived_tests::filters_agree_with_the_sql_path_where_parity_is_intended` is the known case. Cost if wrong: a live filter loses its pin.
- **Ruling C (one frozen schema).** The old schema is frozen as `tests/fixtures/old-catalog-schema.sql`: the `sqlite_master` of an old catalog that `Catalog::open` created fresh and migrated to v14 (not a copy of `catalog/schema.sql`, which lacks every table and column the migrations add), minus the sqlite-vec table `artifact_vec_v2` and its trigger `artifact_vec_v2_cascade_delete`. Those two are frozen apart, in `tests/fixtures/old-catalog-vec.sql`, and only the integration test `tests/cli_cutover.rs` creates them: every operator's catalog holds them, the `codescout` binary that reads it never registers `vec0`, and only a test that registers `vec0` in its own process and runs the binary as a subprocess can show that each reader (immutable, read-only, `VACUUM INTO` snapshot) opens such a file. The in-crate `OldFixture` opens its database without `vec0`, so it applies the schema file alone. The in-crate `OldFixture` and `tests/cli_cutover.rs` both read the schema file (`include_str!`), so one file defines the old database; `catalog::tests::the_frozen_old_schema_is_a_migrated_catalogs_schema` ties both files to a migrated `Catalog` until Task 4 deletes it. There is no migration code after this slice. A real old file at an older schema than the fixture is refused by `OldCatalog::from_connection`, as since E8-4; the remedy text of E8-4 stands (start a build older than E8-4 once). Cost if wrong: the fixture drifts from a real file; mitigated by Task 2's reader-acceptance test.
- **Ruling D (guards).** `catalog_boundary_tests.rs` is deleted (its own text says E8-5 deletes it). `writers_boundary_tests.rs` keeps its forbidden tokens and gains `no_catalog_module_exists`.
- **Ruling E (dead config keys).** `[librarian] chunk_grain` loses its reader with `ChunkGrain`. `ignored_paths.force_include` is removed from `config/project.rs`. A `project.toml` that still sets either key must keep loading (tested). Cost if wrong: a config field and its doc comments live on; no behaviour.
- **Ruling F (anchors).** Box entries and archived plans are history and keep their text. A live anchor (an ADR, law or spec whose `Anchored:` or "rests on" list names a file under `catalog/`) is re-anchored with the box verb to the surviving file, or reaffirmed without an anchor if nothing survives. `codescout box <box> check` for every box that held a hit must be clean.

## Review Focus

- A real old database (not the fixture) given to `cutover plan`, `derive-shadow` and `trackers apply` still reads. Pinned by Task 2's `the_frozen_schema_serves_every_reader`; no test sees a real file, so the operator's read-only census (O2) is the real check.
- A `project.toml` that sets `chunk_grain` or `force_include` loads. Task 4's `a_project_file_with_the_removed_keys_still_loads`.
- A server start in a project whose machine catalog file already exists leaves it byte-identical (E8-4 review M3). Task 4's `a_server_start_leaves_an_existing_catalog_file_untouched`.
- Doctor tests lose no live assertion when their fixture changes from `Catalog` to `TestDocs`. Task 3: tests are renamed or trimmed, a deletion needs a reason in the commit message.
- Every live anchor resolves after the directory is gone. Task 5.

---

### Task 1: The seven live sites stop naming `catalog::`

**Files:**
- Modify: `src/librarian/cutover/old_rows.rs` (gains `AugmentationRow`, `AUGMENTATION_COLUMNS`, `row_from_sql`, `get_by_conn`), `src/librarian/cutover/entries.rs`, `cutover/plan.rs`, `cutover/sidecars.rs` (gains `sidecar_from_row`, `drifting_fields`, and `sidecar_to_row` only if a caller exists), `src/librarian/augmentation_sidecar.rs` (loses the row bridge), `src/librarian/derived/old_catalog.rs` (gains a private `snapshot_to(conn, dest)`), `src/librarian/tools/doctor.rs:1101,1123`.
- Test: the moved items' own tests go with them.

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: `cutover::old_rows::{AugmentationRow, AUGMENTATION_COLUMNS, row_from_sql, get_by_conn}` (same signatures as in `catalog/augmentation.rs`; `get_by_conn(conn: &rusqlite::Connection, artifact_id: &str) -> rusqlite::Result<Option<AugmentationRow>>` or the file's own error type); `cutover::sidecars::{sidecar_from_row(row: &AugmentationRow) -> AugmentationSidecar, drifting_fields(...)}`. After this task `grep -rn 'catalog::' src --include=*.rs` outside `src/librarian/catalog/` and `cfg(test)` code is empty.

- [ ] **Step 1: Scout.** Read `catalog/augmentation.rs` (the row, the columns, `row_from_sql`, `get_by_conn` and their tests), `augmentation_sidecar.rs:150-210,330-390` (the bridge) and `catalog/mod.rs:736` (`snapshot_catalog`). Confirm the call lists in the scout facts (`grep -rn 'from_row\|to_row\|drifting_fields\|snapshot_catalog' src tests`). Make every `AugmentationSidecar` field the free functions need `pub` only if it is not already.
- [ ] **Step 2: Move** the items per Ruling A. Move the tests of `row_from_sql` and `snapshot_catalog` with them (they need a connection: use a raw in-memory connection with the table created by the test, not `Catalog`; Task 2 swaps it for `OldFixture`). Delete nothing else. Keep the old definitions in `catalog/` until Task 4 only if a still-compiling `catalog/` test needs them; otherwise delete them here.
- [ ] **Step 3: Verify the seven sites.** Run the scratch scout again (delete `catalog/` and `pub mod catalog;` in the worktree, `cargo check --lib --no-default-features`, then `git checkout -- . && git reset -q`). Expected: no `E0433` at the seven sites; the remaining errors are `cfg(test)`-free live code only if the lib check stops there. Report the exact list.
- [ ] **Step 4: Run** `cargo clippy --workspace --all-targets --features local-embed -- -D warnings`, the same with `--no-default-features`, and `cargo test --lib --no-default-features doctor cutover derived augmentation_sidecar`. Expected: clean, green.
- [ ] **Step 5: Commit** (`refactor(librarian): the old-row types leave catalog/ for cutover/ (E8-5 T1)`).

### Task 2: One frozen old-schema fixture; the cutover and tools tests use it

**Files:**
- Create: `tests/fixtures/old-catalog-schema.sql`, `src/librarian/old_fixture.rs` (`#[cfg(test)] mod old_fixture;` in `src/librarian/mod.rs`).
- Modify: `src/librarian/cutover/testkit.rs`, `cutover/plan.rs`, `cutover/old_rows.rs`, `cutover/rewrite.rs` (tests), `src/librarian/tools/testfixture.rs:244` (`old_catalog_seeded`), `tools/find_derived_tests.rs`, `tools/link_dir_tests.rs`, `tools/link_write_tests.rs`, `src/cli/cutover.rs:975`, `tests/cli_cutover.rs`, `tests/cli_doc.rs:727-768`.
- Test: `the_frozen_schema_serves_every_reader` (in `old_fixture.rs`).

**Interfaces:**
- Consumes: Task 1 (`AugmentationRow`, `AUGMENTATION_COLUMNS`, `row_from_sql` in `cutover::old_rows`).
- Produces: `pub(crate) struct OldFixture { pub(crate) conn: rusqlite::Connection }` with `OldFixture::new() -> OldFixture` (an in-memory database with the frozen schema applied, no migrations, no triggers) and one method per old-API call the tests make (scout facts): `upsert_artifact`, `upsert_artifact_and_mint_slug`, `ensure_slug`, `get_artifact`, `upsert_augmentation`, `get_augmentation`, `insert_event`, `insert_event_with`, `insert_link`, `insert_observation`, `insert_entry_cite_with`, `upsert_source`, `insert_event_edges`; plus `snapshot_to_file(&self, dest: &Path)` for `VACUUM INTO`. Names may follow the old functions; each method writes the same column values the old writer wrote (read the old function; port only what a test observes, e.g. the slug algorithm of `ensure_slug`). `cutover::testkit::{catalog_with, old_catalog_with, old_catalog_file, add_doc, add_doc_at, add_event, add_edge, ...}` keep their names and shapes but take `&OldFixture`.

- [ ] **Step 1: Write the failing test** `the_frozen_schema_serves_every_reader`: `OldFixture::new()` passes `OldCatalog::from_connection`; every name in `AUGMENTATION_COLUMNS` is a column of `artifact_augmentation` (`PRAGMA table_info`); the export's narrow check (`connect_old_for_reading` plus the export's two statements) accepts it. Run it: FAIL (no fixture).
- [ ] **Step 2: Freeze the schema.** Copy `catalog/schema.sql` to `tests/fixtures/old-catalog-schema.sql`; remove the audit triggers and any sqlite-vec table; add a header comment that it is frozen and dies with `cutover/` in E8-6. `OldFixture::new` applies it via `include_str!`. Run Step 1: PASS.
- [ ] **Step 3: Port the call sites.** Replace `Catalog`/`catalog::*` in the files above, mechanically, one file per commit-sized group. In `tests/cli_cutover.rs` (an integration test, so no `cfg(test)` crate items) open a `rusqlite::Connection` on a temp file, execute the frozen schema (`include_str!("fixtures/old-catalog-schema.sql")`) and insert rows with raw SQL helpers local to the file. `tests/cli_doc.rs` `seeded_note` writes a row nothing reads (E8-4 review M4): delete the row seed and its stale doc comments, keep the note.
- [ ] **Step 4: Apply Ruling B** to `find_derived_tests::filters_agree_with_the_sql_path_where_parity_is_intended`: read the whole test, drop the `Catalog` and the `sql(...)` oracle, and assert the derived `index(filter)` result against the literal id sets the SQL side returned (compute them once by running the old version, then write them as literals); rename it to say what it now claims; keep each "ruled divergence" assertion. List any other test deleted under Ruling B in the commit message with its claim.
- [ ] **Step 5: Run** `cargo test --lib --no-default-features cutover tools::link tools::find_derived derived`, and `cargo test --test cli_cutover --test cli_doc --no-default-features`. Expected: green; test count of `cutover` unchanged except named deletions. Run clippy both feature sets.
- [ ] **Step 6: Commit** in groups (`test(cutover): ...`, `test(librarian): ...`), each ending with the trailer.

### Task 3: The doctor tests leave `Catalog`

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (the `mod tests` fixtures at ~5226-5290, 6070, 10490 and the 152 open sites), `doctor/derived_tests.rs`, `doctor/umbrella_tests.rs`, `doctor/scope.rs` tests, `link_scan` tests that still take a `Catalog`.
- Test: the existing doctor tests, unchanged in claims.

**Interfaces:**
- Consumes: Task 2 only for the name pattern.
- Produces: in the doctor test module, `struct TestDocs { rows: Vec<ArtifactRow> }` with `TestDocs::new()`, `add(&mut self or &self (RefCell), row: &ArtifactRow)`, and the existing helper names kept: `test_docs(&TestDocs)`, `served(ds, &TestDocs)`, `entry_indegree(door, &TestDocs)`, `seed_artifact`, `seed_ledger`, `seed_live_bug`, `seed_bug`, `seed_declared`. Doctor uses `Catalog` as a list of `(id, abs_path, kind, status)` only; no SQL is read from it except `entry_indegree`'s `SELECT abs_path, status` (the 15 `cat.conn` sites).

- [ ] **Step 1: Scout** the 15 `cat.conn` sites and `art_upsert` calls (17); confirm each reads only `artifact` rows. Report any other table.
- [ ] **Step 2: Implement `TestDocs`** and change `Catalog::open_in_memory().unwrap()` → `TestDocs::new()`, `&Catalog` → `&TestDocs`, `art_upsert(cat, &row)` → `cat.add(&row)`. `test_docs` returns the rows sorted by `abs_path`, as the SQL did. `entry_indegree` takes the rows in `abs_path` order.
- [ ] **Step 3: Check the order contract.** A test that relied on SQL `ORDER BY abs_path` keeps the sort. Add no new test; the existing ones are the oracle.
- [ ] **Step 4: Run** `cargo test --lib --no-default-features doctor link_scan`. Expected: the same pass count as before (record the count at the start and the end). Clippy both feature sets.
- [ ] **Step 5: Commit** (`test(doctor): the fixture documents live in TestDocs, not an old catalog (E8-5 T3)`).

### Task 4: `catalog/` and its guards go; the dead keys go

**Files:**
- Delete: `src/librarian/catalog/` (all, with `graft.rs`, `migrate_v6.rs`, `schema.sql`), `src/librarian/catalog_boundary_tests.rs`; the `pub mod catalog;` and `mod catalog_boundary_tests;` lines in `src/librarian/mod.rs`.
- Modify: `src/librarian/writers_boundary_tests.rs`, `src/config/project.rs` (remove `force_include`), `src/librarian/tools/read_door_tests.rs:926-930` (drop the `chunk_grain` probe row), `src/librarian/tools/mod.rs` and others only where a comment names `catalog::`.
- Test: `no_catalog_module_exists`, `a_project_file_with_the_removed_keys_still_loads`, `a_server_start_leaves_an_existing_catalog_file_untouched`.

**Interfaces:**
- Consumes: Tasks 1-3 (nothing outside `catalog/` and `cfg(test)`-free code names it; `grep -rn 'librarian::catalog\|Catalog::' src tests` finds only comments).
- Produces: no `catalog` module. `writers_boundary_tests::no_catalog_module_exists` asserts `!root.join("src/librarian/catalog").exists()`.

- [ ] **Step 1: Write the three failing tests.** `no_catalog_module_exists` fails while the directory exists. `a_project_file_with_the_removed_keys_still_loads` loads a `project.toml` that sets `[librarian] chunk_grain = false` and `[ignored_paths] force_include = ["x"]` and asserts load success (it passes now and must keep passing). `a_server_start_leaves_an_existing_catalog_file_untouched` writes a byte string at the machine catalog path, runs `build_tool_context_with`, and asserts the file is byte-identical and no `-wal`/`-shm` side file appeared (E8-4 review M3).
- [ ] **Step 2: Delete** the directory, the boundary test file and the module lines; remove the `force_include` field and its plumbing in `config/project.rs`; drop the probe row. Fix each compile error without a stub. Delete code that only the module used and that clippy now reports dead (named in the commit message).
- [ ] **Step 3: Run** `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` and with `--no-default-features`; `cargo test --lib --no-default-features`; every integration target (`--test '*'`). Expected: green, except the known attribution-directory-swap flakes (pass alone).
- [ ] **Step 4: Commit** (`refactor(librarian): delete catalog/ (E8-5 T4)`).

### Task 5: Docs, anchors, the gate

**Files:**
- Modify: `.codescout/memories/*` and `docs/` pages that state the old catalog code exists (`artifact-cutover.md`, `cross-machine-catalog-resume.md`, `docs/architecture/*`, `docs/TAXONOMY.md`, `CLAUDE.md` only if it names `catalog/`), the live anchors of Ruling F, `.codescout/memories/artifact-identity-state.md` after the merge.
- Test: `codescout box <box> check` for every box that held a hit.

**Interfaces:** Consumes Tasks 1-4. Produces: no live doc says the old catalog is opened, migrated or exported through a `catalog` module.

- [ ] **Step 1: List the live anchors.** `grep -rln 'src/librarian/catalog' docs/boxes/knowledge docs/boxes/quality/probes docs/boxes/runtime docs/conventions docs/manual docs/architecture .codescout/memories src/prompts scripts` and keep only files whose line is an anchor (`Anchored:`, a `rests on` list) or live prose. Box entries of other kinds are history: leave them.
- [ ] **Step 2: Re-anchor** each with the box verb; run `codescout box <box> check` per box; stage by exact name.
- [ ] **Step 3: Prose.** Fix live prose to the current situation (the old catalog is read by raw SQL in `cutover` and `derived::old_catalog` only; no tool migrates it). The cutover manual's remedy for an old-schema file stays as E8-4 wrote it.
- [ ] **Step 4: Gate.** `TMPDIR=/dev/shm ./scripts/gate.sh` in the background. Expected: exit 0.
- [ ] **Step 5: Whole-branch review** (Opus, recon + lion + testing lenses), then the merge asks for the operator's word.

---

**Self-review notes.** Spec coverage: roadmap E8-5 row (freeze fixture T2, inline items T1, delete `catalog/`, `graft.rs`, `migrate_v6.rs` T4, delete the boundary guard T4, `snapshot_catalog` T1, `scope_of` stays for E8-6). D6 dead keys T4 (Ruling E). E8-4 carried items: M3 and M4 covered; M2 (guard misses forms) not taken, the `Catalog` token stays forbidden. Type consistency: `OldFixture` methods are named once in Task 2 and used in Tasks 2 and 3 only through `testkit`; Task 3 uses its own `TestDocs`.
