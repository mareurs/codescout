# E8-6: the migration source goes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Delete the one-time migration source (`cutover/`, `cli/cutover.rs`, `cli/derive_shadow.rs`, `derived/diff.rs`, `derived/old_catalog.rs`, `old_fixture.rs`, the frozen old-schema fixtures) and every live surface that still reads an old `catalog.db`: the catalog-facts precondition of `trackers apply` and `doctor fix=export_augmentations`. After this slice no code opens an old catalog.

**Architecture:** First the three items that live code needs leave the dying modules, with no behaviour change (T1). Then the two live readers of an old catalog go, each with its flags, schema fields and texts (T2 `trackers apply`, T3 `doctor fix`). Only then the modules go (T4). T5 is docs, state and the gate. T6 is the companion plugin, in another repository, on the operator's word. Each task leaves a green tree.

**Tech Stack:** Rust, clap, the box verbs for anchors.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (row E8-6; rulings R2, R4; § Migration census, which records that the migration run is done for every git repository). ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`.

**Read first:** `codescout box runtime/context-migration list --kind lesson` (the migration box's open lessons).

## Global Constraints

- Work in worktree `../codescout-wt/e8-6`, branch `e8-6`, from `experiments`. Merge only on the operator's word.
- No live read path, tool, CLI verb or startup step opens an old `catalog.db` after T4. `bundled/file-provenance.py` `catalog_paths()` is not code of the server: it reads the file read-only for old transcripts and degrades to UNKNOWN when the file is gone (its docstring says so). It stays.
- Box entries, issues, archived plans, specs and research notes are history and keep their text. Agent-facing prompt text (`src/prompts/`, tool schemas, refusal and hint strings) states the current situation only, with no history (`src/prompts/README.md`).
- Cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`. The gate is `TMPDIR=/dev/shm ./scripts/gate.sh`, once, at integration. It does not cover the heavy Python suites, server-stack or the ONNX weight tests.
- Test rigor: a test deleted although it still guards live behaviour is an Important finding. Before deleting a test, read its doc comment and any `// mutation:` note. Each deleted test group is named in the commit message with the contract it pinned, or with its twin.
- Commits: stage exact names, check `git diff --cached --name-only` in a separate call, then `git commit -m ... -- <paths>`. Never `git rm -r <dir>`: name each file. The rustfmt hook refuses unformatted Rust.
- A peer session holds uncommitted changes in the main checkout to `src/librarian/mod.rs`, `src/librarian/adapter.rs` and a new `src/tools/librarian_adapter.rs` (line 437 sets `old_catalog_path`). T3 removes that field. Expect a conflict at integration; the integrator resolves it after the peer commits.

## Scout facts (measured 2026-12-06 on `experiments` `a1949929e`; the plan relies on these)

- Importers of the dying modules outside them (grep of `src`, `tests`): `cli/trackers.rs:26,30,31,33,34`; `cli/trackers/tests.rs:2`; `tracker_migration/inventory.rs:22` (`code_refs::paths_named_in`); `tracker_migration/plan.rs:37` (`sidecars::declared_sidecar`); `tools/event_create.rs:311,323` (`code_refs::read_by_a_program`, a live write path); `tools/doctor.rs:1100,1122,1231` and its tests (the fix); `derived/guard.rs:310` (test: `old_catalog::SIDE_FILE_SUFFIXES`); `tools/testfixture.rs:244-249`, `tools/link_dir_tests.rs:12,59,501`, `tools/link_write_tests.rs:40,48` (fix tests); `librarian/mod.rs:8,15`, `derived/mod.rs:10,15`, `cli/mod.rs:17-18`, `main.rs:427,465,815,818`.
- `cutover/code_refs.rs` (811 lines) imports only `identity::key`, `identity::key_space`, `read_door` and `augmentation_sidecar::SIDECAR_DIR`. It moves whole.
- `tracker_migration/` is temporary (claude-plugins `codescout-companion/skills/migrating-trackers/references/removal.md`), so `code_refs` cannot live there although the roadmap said so: `event_create` outlives it.
- Already gone, no task: `scope_of`/`Scope` have no caller outside `derived/old_catalog.rs` (E8-5 `e6b8d3df1`); `worktree_registration` is only a table in `tests/fixtures/old-catalog-schema.sql:141`. `DocSource::of_members` has a live caller (`tools/doctor/population.rs:740`) and stays.
- `doctor`'s one fix: `run_fix` (`tools/doctor.rs:1187`), `stamp_augmentation_declaration` (`:1170`), helpers from about `:1080`. Its surfaces: `librarian` schema fields `fix`, `root`, `confirm` (`tools/librarian.rs:103-106`, doctor-only); CLI `--fix`, `--root`, `--confirm` (`cli/doctor.rs:38-50,113-116`) and the write lock (`cli/write_lock.rs:230-241`); `ToolContext.old_catalog_path` (`tools/mod.rs:104-106,186-225,316`; `librarian/mod.rs:130,507,738,791,806`; `adapter.rs:558`; `tests/librarian/{audit_doc_refs/checkout.rs:89,reindex_concurrency.rs:187,timemachine_smoke.rs:35}`); hint strings `tools/doctor/population.rs:819`, `tools/append_entry.rs:1355`; the param-probe floor `28` in `tools/librarian.rs:400-414`.
- `trackers apply` precondition (a): `catalog_facts`, `CatalogCheck`, `NO_OLD_CATALOG`, `NO_OLD_ROWS`, `ApplyEnv.{librarian_db,data_dir}`, flags `--no-old-catalog`, `--old-root` (`cli/trackers.rs:110-113,176-184,674-712,814,833,1215-1316`). `review.dropped` has other sources (sections, frontmatter keys) and stays. 19 lines of `cli/trackers/tests.rs` and `tests/cli_trackers.rs` name the old catalog or the flags.
- Agent-facing text naming the fix or the cutover: `src/prompts/guides/librarian-runtime.md:40`, `src/prompts/guides/librarian.md:157,164`. Docs: `docs/manual/src/concepts/{tracker-migration.md:55-56,172-180, catalog-gc.md:31-32, artifact-cutover.md, artifact-cli.md:63}`, `docs/manual/src/{SUMMARY.md:62, experimental/index.md:31}`, `docs/architecture/augmented-artifacts.md:68`, `docs/conventions/cross-machine-catalog-resume.md:51-54`.

## Rulings

- **Ruling A (where the survivors go).** `cutover/code_refs.rs` moves to `src/librarian/code_refs.rs` with its tests (`git mv`). `declared_sidecar` moves to `augmentation_sidecar.rs` as `pub(crate) fn declared_sidecar(doc_text: &str) -> Option<String>`, using that module's own `parse_declaration` and `Declaration`, with its test `a_declared_sidecar_path_is_read_from_the_frontmatter`. `SIDE_FILE_SUFFIXES` moves to `derived/guard.rs` as `pub(crate) const SIDE_FILE_SUFFIXES: [&str; 3] = ["-wal", "-shm", "-journal"];`, since it names the derived catalog's side files there. Cost if wrong: one module at the librarian top level that a later refactor may file under `identity/`.
- **Ruling B (retired flags).** `trackers apply` keeps `--no-old-catalog` and `--old-root <path>` as hidden flags that are accepted and ignored, as `audit-doc-refs --no-emit-tracker` is: five Claude Code profiles cache the `migrating-trackers` skill, and an old copy still passes them. Help text does not list them. Cost if wrong: two dead flags until the skill's removal manifest runs.
- **Ruling C (a caller who asks doctor for a fix).** `doctor` with a `fix` argument (any value), or the CLI with `--fix`, refuses in one line and writes nothing: ``doctor only reads; it has no `fix`. Author a missing sidecar by hand and commit it.`` A refusal, not a silent scan, because the caller asked for a write that cannot happen (IRON LAW 6). `root` and `confirm` are dropped with no special handling: they meant something only with `fix`.
- **Ruling D (what may be deleted).** A test inside a deleted module goes with it unless it tests a moved item (Ruling A): those tests move. A test elsewhere whose only claim is about the old catalog, the catalog-facts check or the fix goes. Before deleting a `derived/diff.rs` test, check whether it asserts derived-index behaviour with literal expectations; such a test moves to the derived module it pins.
- **Ruling E (out of scope).** The E7e-5 carry items that do not import the migration source (`timemachine_full_chain`, `ReadResolution`, `get_table::load_root_and_rel_path`, `seeded_from_current_row`/`status_from_current_row`, `cross_root_cites_edges`, `scope_fallback`) are not in this slice. T5 lists them in the roadmap as the E8 tail. Cost if wrong: the series ends with six small dead paths filed, not fixed.
- **Ruling F (anchors).** A live anchor (ADR, law or spec whose anchor list names a deleted file) is re-anchored with the box verb to the surviving file, or reaffirmed without an anchor. `codescout box <box> check` is clean for every box that held a hit.

## Review Focus

- A machine where an old `catalog.db` still exists, readable or garbage: `trackers apply`, `doctor` and server start never open it. T2 `apply_ignores_an_old_catalog_file_on_the_machine`; T3 keeps `librarian/mod.rs`'s startup test at `:806`.
- An old skill copy passes `--no-old-catalog` or `--old-root /x` to `trackers apply`: the call runs as without them. T2 `the_retired_apply_flags_are_accepted_and_ignored`.
- An agent passes `fix=export_augmentations` (or `fix` alone, or the CLI `--fix x`): one-line refusal, no file written. T3 `doctor_refuses_a_fix_and_writes_nothing`.
- `doc(action="event")` on a file that code reads by content keeps refusing the text twin after the `code_refs` move. The existing `event_create` tests run in T1.
- `codescout cutover ...` or `codescout derive-shadow ...`: clap's unrecognized-subcommand error, exit 2, nothing written. T4 `the_migration_subcommands_are_gone`.

---

### Task 1: the survivors leave the migration modules

**Files:**
- Move: `src/librarian/cutover/code_refs.rs` → `src/librarian/code_refs.rs`
- Modify: `src/librarian/mod.rs` (`pub(crate) mod code_refs;`), `src/librarian/cutover/mod.rs`, every `cutover::code_refs` user (`cli/trackers.rs:30`, `tracker_migration/inventory.rs:22`, `tools/event_create.rs:311,323`, files inside `cutover/`)
- Modify: `src/librarian/augmentation_sidecar.rs` (gains `declared_sidecar` and its test), `src/librarian/cutover/sidecars.rs` (loses them), `tracker_migration/plan.rs:37`
- Modify: `src/librarian/derived/guard.rs` (gains `SIDE_FILE_SUFFIXES`; test at `:310` imports it from `super`), `src/librarian/derived/old_catalog.rs` (imports it from `guard`)

**Interfaces:**
- Produces: `crate::librarian::code_refs::{CodeRefs, LINK_MODE, AUDIT_DIR, DATA_EXTENSIONS, read_by_a_program, paths_named_in}` with unchanged signatures; `crate::librarian::augmentation_sidecar::declared_sidecar(doc_text: &str) -> Option<String>`; `crate::librarian::derived::guard::SIDE_FILE_SUFFIXES`.

- [ ] **Step 1:** `git mv` the file, add the module line, repoint every `cutover::code_refs` path. Keep visibility as needed by the callers (`pub(crate)` unless a test under `tests/` needs `pub`).
- [ ] **Step 2:** Move `declared_sidecar` and its one test (Ruling A). `cutover/sidecars.rs` imports it from `augmentation_sidecar` until T4.
- [ ] **Step 3:** Move `SIDE_FILE_SUFFIXES` (Ruling A).
- [ ] **Step 4:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib --no-default-features -- code_refs tracker_migration event_create augmentation_sidecar derived::guard cutover`. Expected: PASS, the same test count as before the move for these filters (record both counts in the report).
- [ ] **Step 5:** Commit `refactor(librarian): code_refs, declared_sidecar and the side-file suffixes leave the migration modules (E8-6 T1)`.

### Task 2: `trackers apply` stops reading an old catalog

**Files:**
- Modify: `src/cli/trackers.rs` (delete `catalog_facts`, `CatalogCheck`, `NO_OLD_CATALOG`, `NO_OLD_ROWS`, `ApplyEnv` fields `librarian_db`/`data_dir` and `ApplyEnv` itself if it becomes empty, `ApplyRequest.{no_old_catalog, old_root}`, the imports at `:26,31,33,34`; make the two flags hidden and ignored per Ruling B)
- Modify: `src/cli/trackers/tests.rs`, `tests/cli_trackers.rs`
- Modify: `docs/manual/src/concepts/tracker-migration.md` (flag rows `:55-56` go; § "When `apply` refuses on the old catalog" goes)
- Box: close bug `2026-11-28-trackers-apply-cannot-select-an-alternate-old-catalog-root` `wontfix`, reason: the catalog-facts check is deleted in E8-6.

**Interfaces:**
- Consumes: T1's `crate::librarian::code_refs` paths.
- Produces: `trackers apply` with no catalog precondition; precondition (b) onward unchanged.

- [ ] **Step 1: Write the failing tests** in `src/cli/trackers/tests.rs`:
  - `apply_ignores_an_old_catalog_file_on_the_machine`: a fixture whose environment names an existing file of garbage bytes as the old catalog (`LIBRARIAN_DB` or the `ApplyEnv` seam the current tests use), no flag; `apply` exits 0 and writes the mapped files. Before the change it refuses or errors.
  - `the_retired_apply_flags_are_accepted_and_ignored`: the CLI parse of `trackers apply <m> --no-old-catalog --old-root /x` succeeds, and the run equals the run without them (same `written` set).
- [ ] **Step 2:** Run them. Expected: FAIL (the first refuses on the old catalog; the second may pass on parse, then must still pass after).
- [ ] **Step 3:** Delete precondition (a) and its plumbing. Delete the tests whose only claim is that check (`apply_without_an_old_catalog_refuses_unless_the_flag_is_given`, `an_old_catalog_with_rows_only_for_another_repository_counts_as_none`, `apply_accepts_multiple_old_catalog_roots` and the `old_catalog_file` cases near `:1101-1226`); drop `no_old_catalog: true` where a test set it only to pass the check. Remove the `cutover::testkit` import at `:2`.
- [ ] **Step 4:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --no-default-features trackers`. Expected: PASS.
- [ ] **Step 5:** Edit the manual page. Close the bug (`codescout box quality/bugs close <key> wontfix --text reason -`, then run the git line it prints).
- [ ] **Step 6:** Commit `refactor(trackers): apply stops reading an old catalog (E8-6 T2)`, naming the deleted tests and the contract (the catalog-facts precondition).

### Task 3: `doctor` loses its one fix

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (delete `run_fix`, `stamp_augmentation_declaration` and helpers only they call; add the Ruling C refusal; module docs `:36`, `:449`; delete the fix tests near `:12879-13506` that use `old_fixture_seeded`)
- Modify: `src/librarian/tools/librarian.rs` (schema fields `fix`, `root`, `confirm` go; re-measure the param-probe floor `28` from the sweep's own coverage line and update its comment chain)
- Modify: `src/cli/doctor.rs` (`--fix`, `--root`, `--confirm` go; `--fix` refuses per Ruling C; `takes_the_write_lock` and the lock path go), `src/cli/write_lock.rs` (`doctor_takes_the_lock_only_with_a_fix` becomes `doctor_never_takes_the_lock`)
- Modify: `src/librarian/tools/mod.rs` (`ToolContext.old_catalog_path`, the builder field and `with_old_catalog_path`), `src/librarian/mod.rs` (`:507`, `:738`, `:791`; `LibrarianPaths.catalog` goes if nothing else reads it; keep the startup test at `:806` with a literal path), `src/librarian/adapter.rs:558`, `tests/librarian/{audit_doc_refs/checkout.rs, reindex_concurrency.rs, timemachine_smoke.rs}`, `src/librarian/tools/testfixture.rs` (`old_fixture_seeded` goes)
- Modify: `src/librarian/tools/link_dir_tests.rs`, `src/librarian/tools/link_write_tests.rs` (the fix tests and their old-catalog helpers go)
- Modify: hint strings `src/librarian/tools/doctor/population.rs:819` (drop the fix clause), `src/librarian/tools/append_entry.rs:1355` (drop the doctor clause; keep "If the tracker is yours, commit its shape as a sidecar.")
- Modify: `src/prompts/guides/librarian-runtime.md:40`, `src/prompts/guides/librarian.md:157,164`; `docs/manual/src/concepts/catalog-gc.md:31-32`, `docs/manual/src/experimental/index.md:31`, `docs/conventions/cross-machine-catalog-resume.md:51-54`; check `docs/PROBES.md:80`
- Check: `TOOL_SURFACE_CHAR_BUDGET` and any test that pins the `librarian` schema text.

**Interfaces:**
- Consumes: nothing from T2.
- Produces: `doctor` with no write path; `ToolContext` with no `old_catalog_path`.

- [ ] **Step 1: Write the failing test** `doctor_refuses_a_fix_and_writes_nothing` in `tools/doctor.rs` tests: for each of `{"fix": "export_augmentations"}`, `{"fix": "x"}`, `{"fix": "export_augmentations", "confirm": true}` on a checkout with an undeclared augmentation-shaped document, the call is a recoverable refusal whose message contains `` it has no `fix` `` and `commit it`, and the checkout's files are byte-equal before and after. Also a CLI test in `cli/doctor.rs`: `--fix export_augmentations` refuses with the same line.
- [ ] **Step 2:** Run it. Expected: FAIL (today the fix runs a dry run).
- [ ] **Step 3:** Delete the fix, its surfaces and the field (Files above); add the refusal.
- [ ] **Step 4:** Reword the two hint strings and the guide lines. State the current situation only.
- [ ] **Step 5:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --no-default-features -- doctor librarian write_lock link_dir link_write append_entry` and the three `tests/librarian` targets. Expected: PASS. Re-measure the floor and the surface budget from their own failure lines if they fail, and record the old and new numbers in the report.
- [ ] **Step 6:** Commit `refactor(doctor): the export_augmentations fix and its old-catalog path go (E8-6 T3)`, naming the deleted tests and the contract (the fix's write rules, including the no-write-through-a-link cases of `link_dir_tests` and `link_write_tests`, which die with the only writer they guarded).

### Task 4: the migration modules are deleted

**Files:**
- Delete (each file by name): every file in `src/librarian/cutover/`, `src/cli/cutover.rs`, `src/cli/derive_shadow.rs`, `src/librarian/derived/diff.rs`, `src/librarian/derived/old_catalog.rs`, `src/librarian/old_fixture.rs`, `tests/cli_cutover.rs`, `tests/cli_derive_shadow.rs`, `tests/fixtures/old-catalog-schema.sql`, `tests/fixtures/old-catalog-vec.sql`
- Modify: `src/librarian/mod.rs:8,15`, `src/librarian/derived/mod.rs:10,15`, `src/cli/mod.rs:17-18`, `src/main.rs:427,465,815,818`, `Cargo.toml` (any `[[test]]` entry for the two test files), `src/librarian/derived/testkit.rs:285` (comment), `src/librarian/tools/doctor/population.rs:137` (drop `Default` on `DocSource` if no user remains)
- Modify: `src/librarian/writers_boundary_tests.rs` (add `no_migration_module_exists`)
- Delete: `docs/manual/src/concepts/artifact-cutover.md`; modify `docs/manual/src/SUMMARY.md:62`, `docs/manual/src/concepts/artifact-cli.md:63`, `docs/architecture/augmented-artifacts.md:68`

**Interfaces:**
- Consumes: T1-T3 (no importer of the dying modules remains).

- [ ] **Step 1: Write the guard tests.** In `writers_boundary_tests.rs`, `no_migration_module_exists`: each deleted source path above does not exist under `CARGO_MANIFEST_DIR`. In `src/main.rs` tests (or the CLI parse tests that already exist), `the_migration_subcommands_are_gone`: parsing `codescout cutover plan` and `codescout derive-shadow` fails with clap's `InvalidSubcommand` kind.
- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3:** Grep once more for importers (`cutover::`, `derive_shadow`, `derived::diff`, `old_catalog::`, `old_fixture`) outside the files to delete; expected none. Apply Ruling D to each test in `derived/diff.rs` before deleting it. Delete the files by name and the module lines.
- [ ] **Step 4:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo check --workspace --all-targets --no-default-features` and `cargo clippy` with the gate's flags, then `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --no-default-features -- writers_boundary the_migration_subcommands_are_gone`. Expected: clean, PASS.
- [ ] **Step 5:** Edit the manual and architecture pages. Run `mdbook build docs/manual` if the gate does not.
- [ ] **Step 6:** Commit `refactor(librarian): delete the migration source: cutover, derive-shadow, the shadow diff, the old-catalog reader (E8-6 T4)`, naming the deleted test groups and the contract (the one-time migration, done per the roadmap's census section).

### Task 5: docs, state, anchors, gate

**Files:**
- Modify: the E8 roadmap (row E8-6 done; Ruling E's tail list; the machine files for the operator to remove: `~/.local/share/librarian/catalog.db` with `-wal`/`-shm`, the two `catalog.db.bak-*`, `.old-catalog-snapshot-*`, the cutover reports, Qdrant collections `artifact_chunks_*`, the 0-byte `.codescout/librarian.db`; `vector-cache.db` stays)
- Modify: `CHANGELOG.md` (one bullet: `codescout cutover`, `codescout derive-shadow` and `doctor fix=export_augmentations` are gone; `trackers apply` no longer reads an old catalog)
- Modify: `.codescout/memories/artifact-identity-state.md` (STATE paragraph for E8-6; then refresh its anchors file)
- Box: Ruling F for every live anchor that named a deleted file (`codescout box <box> check` per box)
- Box `runtime/context-migration`: each open lesson whose rule exists only because of `cutover` or the old catalog loses its tool. Close it `done` or `dropped` with a one-line reason, or promote the part that still holds for any per-checkout migration (`2026-12-06-a-session-in-a-linked-worktree-writes-catalog-state-under` and `2026-12-06-before-an-export-check-the-branch-against-its-upstream-and` are the known candidates). At least: `2026-12-06-cutover-export-cites-a-bare-id-to-the-one-ledger-that`, `2026-12-06-cutover-build-refuses-again-whenever-a-commit-after-the`, `2026-11-28-cutover-export-rewrites-relative-links-to-wikilinks-in`, `2026-11-25-doc-move-keeps-the-old-catalog-row-until-a-reindex-and-the`; read the rest of the list for others.
- Box `quality/bugs`: close `2026-12-05-cutover-export-rewrites-a-bare-token-to-the-repository-s` `fixed`, reason: repairs done (eduplanner-ui `535d5149`, backend-kotlin `e39f54667`, claude-plugins `1256b74e`) and the export code is deleted.
- Check: `codescout audit-doc-refs --no-emit-tracker --fail-on high --baseline scripts/audit-doc-refs-baseline.txt` exits 0; regenerate the baseline only if the new findings are links to deleted pages from history files.

- [ ] **Step 1:** Edit the files and anchors. Each `box check` clean.
- [ ] **Step 2:** Run `TMPDIR=/dev/shm ./scripts/gate.sh` in the worktree. Expected: exit 0.
- [ ] **Step 3:** Commit `docs(artifact-identity): E8-6 lands; the machine files are the operator's to remove (E8-6 T5)`.

### Task 6 (claude-plugins, on the operator's word): the skill stops naming the cutover

**Files (repository `../claude-plugins`):**
- Modify: `codescout-companion/skills/migrating-trackers/SKILL.md` (Step 0.3 "Catalog facts" goes; the Quick reference keeps its rows), `references/recovery.md`, `migrating-trackers.test.sh`, `tests/scenarios/migrating-trackers.md`, `buddy/skills/prompt-hamsa/references/migration.md` (the cutover mention)

- [ ] **Step 1:** Ask the operator before writing into the other repository.
- [ ] **Step 2:** Edit, run `codescout-companion/skills/migrating-trackers/migrating-trackers.test.sh`. Expected: PASS.
- [ ] **Step 3:** Commit there by exact names. A release (`./scripts/release.sh codescout-companion patch`, and `buddy` for the hamsa file) waits for the operator's word.
