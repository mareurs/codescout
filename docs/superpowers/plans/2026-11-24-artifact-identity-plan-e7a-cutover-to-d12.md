# Artifact identity Plan E7a: the cutover tool reaches D12 — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout cutover` exports every catalog-only fact that the operator's 2026-11-24 rulings give a file home, so the one migration window of decision D11 loses only what the rulings let go.

**Architecture:** Four changes to the existing tool (`src/librarian/cutover/`, `src/cli/cutover.rs`) and to the one event-home rule it shares with `event_create`. (1) The freeze splits: a path that code names blocks a rename, never a content export; a citation rewrite is blocked only where a non-codescout renderer reads the links. (2) An entry document is an event home; a ledger and a collection index are not. (3) A write-origin entry citation becomes a `**Cites:**` line in its entry. (4) `export` deletes a stale `.codescout/derived.db` instead of refusing. Then a dry run on codescout records what is left.

**Tech Stack:** Rust 2021, `git2`, `rusqlite`, the derived index (`src/librarian/derived/`).

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ The store boundary, § Writes, § Cutover). Decisions: D11 and D12 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` (`[[2026-11-22-artifact-identity-e6-e8-remeasure]]`); ADR `[[2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone]]`. The cutover tool's own plan, whose rulings D-R* this plan amends: `docs/superpowers/plans/2026-11-14-artifact-identity-plan-d-cutover-tool.md`.

**Base:** `experiments` at `1fe8ba87d`. Work in a worktree `.worktrees/e7a-cutover-d12-20261124` on branch `feat/e7a-cutover-d12-20261124`.

**Where this sits.** D11 makes E7 and E8a one series that ends with no old catalog. This plan is its first slice, because every later slice deletes code that reads the catalog, and the migration must have run before that. The later slices (every `doc` verb writes files only; `move`, `rekey_prefix`, `gather`, `graft`, the overlay and the guard on the derived index; the migration run; deletion) get their own plans after the inventory `docs/research/data/2026-11-24-e7-old-catalog-inventory.md` (to be committed by the controller from the scout report).

## Global Constraints

- The tool never writes the old catalog, and never runs `git commit`, `git add` or `git mv` (D-R2, unchanged).
- A plan is a function of (`HEAD`, old catalog); uncommitted edits stay invisible (D-R10, unchanged).
- Renames stay frozen exactly as today: every reason `CodeRefs::frozen` gives today still blocks a rename (D12 (1), operator: "ingheata doar redenumirile").
- No refusal or report line names an absolute path (the cutover's existing rule, `report.rs`).
- Every new user-facing string is English and states the current situation only (`src/prompts/README.md`).
- A guide change under `src/prompts/guides/` runs `… cargo test --lib prompts` and keeps the guide repo-neutral.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>` (written `… <filter>` below); `cargo clippy --all-targets -- -D warnings` on the touched crate before each commit; the full `./scripts/gate.sh --check` once, at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached` first; never `--no-verify`; never `git add -f`. Trailer: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Never write to the machine-wide catalog from a test. Tests build their old catalog with the cutover `testkit` (`src/librarian/cutover/testkit.rs`).

## Rulings

- **R1 — Two blocks replace one freeze (D12 (1)).** `CodeRefs::frozen` becomes `CodeRefs::rename_block(&self, rel_path: &str) -> Option<String>`, with today's body and today's reason texts. A new `CodeRefs::rewrite_block(&self, rel_path: &str) -> Option<String>` returns `Some` only for a file under a dot directory or under an mdBook source folder, with today's two reason texts for those cases. Callers: `rename.rs:365` and `src/cli/trackers.rs:334` (tracker migration deletes its sources, so it is a rename) take `rename_block`; `plan_citations` (`plan.rs:313`) takes `rewrite_block`; `texts_with_entries` (`plan.rs:492`) and `document_refusal` (`plan.rs:720`) take neither, so params entries, sidecar declarations, events, links and write cites go into any in-space document of `HEAD`. Cost if wrong: an export edits a file that a program parses by content; T1's report section names each such file, and the gate's own tests over embedded prompts catch the ones the binary reads.
- **R2 — The report names every edited file that code reads.** A new report section `## Edited files that code reads` lists each file the plan edits whose `rename_block` gives a `code …names…` reason, with that reason. It makes the consequence of R1 visible before `export`: an edited `include_str!` file changes the binary, so its commit follows `src/prompts/README.md`. Cost if wrong: one more report section.
- **R3 — An event home is any document but a ledger or a collection index (D12 (2), refined by measurement).** The spec places notes "in a single-writer document, a section of that document; on a shared document (a collection index, a long ledger), an entry document of its own". The dry run of 2026-11-24 gave 44 items the reason `not a single-writer document` (23 events, 21 observations); 42 of them sit on documents that declare no `entry_prefix` and are not collection indexes (5 bug files, 2 specs, 10 box entries of `residuals`, 1 tracker), which are single-writer by construction (one file per record); 2 sit on a ledger (`docs/trackers/archive/fable-tuning-findings.md`). So `event_text::twin_home_refusal` stops reading `single_writer`: a document is a home when its frontmatter parses (or it has none), it declares no `entry_prefix`, and its frontmatter `kind` is not `collection`. An entry document (`entry_kind`) is a home. The refusal texts become `"not a single-writer document: a ledger"` and `"not a single-writer document: a collection index"`; `"kind has no text twin"` stays. Both arms of `event_create` and the cutover read the rule, so it changes in one place. Events on a ledger or a collection index stay `unrecoverable` with that reason: no note-entry writer is built (2 items in codescout; flat ledgers move to collections in the tracker migration). Cost if wrong: a `### ` event heading in an entry document is read as something else; T2 pins that it is not, for a box entry and for a bug file. This replaces default (2) of D12 for ledgers; the controller reports it to the operator.
- **R4 — A write cite becomes a relation line in its entry (D12 (3)).** `old_rows` loads each `entry_cite` row with `origin = 'write'` as `WriteCite { src_artifact_id: String, src_local: String, dst_id: String }` (`src_slug` joined to `artifact.slug`; `dst_ref` read as a 16-hex id). The plan writes `**Cites:** [[<dst key>]]` as the last line of the section that defines `src_local` in the source document, once per (entry, destination), after lines the section already holds. Unrecoverable, with the reason: the source has no row or is outside `HEAD` or the key space; the section is not found; the destination has no grammar form; `already_exported` when the identical line is in the section. Cost if wrong: an entry gains a line a reader shows as prose; the derived index reads it as a `cites` edge from the line inside the entry's span.
- **R5 — `export` deletes a stale derived index (D12 (5)).** When every other precondition of `export` holds and the project write lock is taken, an existing `.codescout/derived.db` and its `-wal`, `-shm` and `-journal` side files are deleted, and the report's first lines say `deleted .codescout/derived.db: a cache that the build rebuilds after the export is committed`. A link, a directory or a tracked file at one of those paths is still refused, as `build` refuses it today. Cost if wrong: a running server that holds the file open writes into an unlinked file until it restarts; the migration window stops every session first (spec § Cutover).
- **R6 — Other params stay reported (D12 (4)).** `REASON_PARAMS_OTHER` and its `unrecoverable` status are unchanged. No task.

## Review Focus

1. A file under `.github/` or an mdBook `src` folder that holds an old citation form: the plan must still leave its links unchanged (R1). Pinned in Task 1.
2. A box entry (`entry_kind: finding`) with a `log:` list that receives an event section: `box check` for its box must report nothing new, and the entry keeps one token (R3). Pinned in Task 2.
3. Two write cites from one entry to one destination, and one entry citing two destinations: one line per destination, a stable order, and a second plan of the exported tree writes nothing (fixed point). Pinned in Task 3.
4. `export` on a checkout where `.codescout/derived.db` is a symbolic link: refused, nothing deleted (R5). Pinned in Task 4.
5. A plan of the exported, committed tree must write nothing, or `build` refuses for ever. Pinned by the fixed-point test in each task and by Task 5's end-to-end run.

---

### Task 1: The freeze splits into a rename block and a rewrite block

**Files:**
- Modify: `src/librarian/cutover/code_refs.rs` (`CodeRefs::frozen` → `rename_block`, new `rewrite_block`)
- Modify: `src/librarian/cutover/plan.rs:313`, `:492`, `:720`; `src/librarian/cutover/rename.rs:365`; `src/cli/trackers.rs:334`
- Modify: `src/librarian/cutover/report.rs` (section of R2), `src/librarian/cutover/mod.rs` doc comment
- Test: inline `mod tests` of `code_refs.rs` and `plan.rs`

**Interfaces:**
- Produces: `pub fn rename_block(&self, rel_path: &str) -> Option<String>`; `pub fn rewrite_block(&self, rel_path: &str) -> Option<String>`; report section heading `## Edited files that code reads` (also a `edited_code_read` array in `--json`).

- [ ] **Step 1: Write the failing tests.** In `code_refs.rs`: rename the existing tests' calls to `rename_block` (they keep their assertions); add `a_path_named_by_code_blocks_the_rename_but_not_the_rewrite` (`rewrite_block("docs/X_Y.md") == None`, `rename_block` is `Some`), `a_dot_directory_and_an_mdbook_page_block_the_rewrite` (both return `Some` with today's texts). In `plan.rs`: `a_params_entry_of_a_file_code_names_is_exported` (a fixture whose `.rs` blob names `docs/t.md`: the entry section is written, no `frozen:` item), `a_citation_in_a_file_code_names_is_rewritten`, `a_citation_in_an_mdbook_page_is_left_and_reported`, `a_file_code_names_is_still_not_renamed`, `an_edited_file_code_reads_is_listed_in_the_report` (markdown and JSON), and `the_plan_of_the_committed_export_writes_nothing` for the code-named fixture.
- [ ] **Step 2: Run them.** `… cutover::` — the new tests fail (no `rename_block`).
- [ ] **Step 3: Implement R1 and R2.** Doc comments name D12 (1) and this plan's R1; the D-R26 sentence in `mod.rs` says renames only.
- [ ] **Step 4: Run.** `… cutover::` and `… cli::trackers` pass; `cargo clippy --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** `feat(cutover): a path that code names blocks only a rename (D12 (1), E7a R1-R2)`.

### Task 2: An entry document is an event home; a ledger and a collection index are not

**Files:**
- Modify: `src/librarian/catalog/event_text.rs` (`twin_home_refusal`, its doc comment and tests at `:567-:630`)
- Modify: `src/librarian/tools/event_create_derived.rs:354` and `event_create.rs:404-430` only if their doc comments name `single_writer`; their behaviour follows the rule
- Modify: `src/librarian/cutover/events.rs` tests that build `single_writer: true` fixtures
- Modify: `src/prompts/guides/librarian.md` (the one `single_writer` line)
- Test: `event_text.rs`, `event_create_derived_tests.rs`, `cutover/events.rs`, `cutover/plan.rs`

**Interfaces:**
- Consumes: nothing from Task 1.
- Produces: `twin_home_refusal(doc: &str, kind: &str) -> Option<&'static str>` with the R3 rule and texts.

- [ ] **Step 1: Write the failing tests.** `event_text.rs`: `a_document_without_the_flag_is_a_home`, `an_entry_document_is_a_home`, `a_ledger_is_not_a_home_and_says_so` (`"not a single-writer document: a ledger"`), `a_collection_index_is_not_a_home_and_says_so` (`kind: collection`), `a_document_whose_frontmatter_does_not_parse_is_not_a_home`, `a_kind_with_no_text_twin_is_refused_first`. `event_create_derived_tests.rs`: `event_create_on_a_box_entry_writes_an_event_section` (the entry file gains one `### ` section with the `<!-- event … -->` comment; `parse_event_sections` reads it back; the derived `entry` rows of the file are unchanged). `cutover/plan.rs`: `a_note_on_a_box_entry_is_exported`, `a_note_on_a_ledger_is_unrecoverable_with_the_ledger_reason`. Review Focus 2: `an_event_section_in_a_box_entry_adds_no_box_check_problem`, built with the lifecycle collection fixtures (`src/librarian/lifecycle/checks/tests.rs`), run the box checks before and after the splice and assert equal problem lists.
- [ ] **Step 2: Run.** `… event_text`, `… event_create_derived`, `… cutover::` — new tests fail.
- [ ] **Step 3: Implement R3.** Rewrite the existing assertions that a flagged ledger or entry is refused for the entry case (an entry is now a home); the flag fixtures in `cutover/events.rs` may drop the flag.
- [ ] **Step 4: Run** the three filters plus `… prompts`; clippy.
- [ ] **Step 5: Commit** `feat(events): an entry document is an event home; a ledger and a collection index are not (E7a R3)`.

### Task 3: A write cite becomes a `**Cites:**` line in its entry

**Files:**
- Modify: `src/librarian/cutover/old_rows.rs` (`OldRows.write_cites: Vec<WriteCite>`, `WRITE_CITES_SQL`, `count_write_cites` → `load_write_cites`)
- Modify: `src/librarian/cutover/plan.rs` (`plan_write_cites` writes through `open_document`/`OpenDocument::close`)
- Modify: `src/librarian/cutover/links.rs` if the splice helper for a line in a section lives there; else a new `pub fn export_write_cites(rel_path: &str, text: &str, cites: &[(String, Option<String>)]) -> (String, Vec<Item>)` in a new `src/librarian/cutover/write_cites.rs` (pair: `(src_local, dst form)`)
- Test: inline tests of the touched modules; `old_rows.rs::only_write_cites_are_counted` is rewritten as `only_write_cites_are_loaded`

**Interfaces:**
- Consumes: `CodeRefs` blocks (Task 1) only through `document_refusal`.
- Produces: `pub struct WriteCite { pub src_artifact_id: String, pub src_local: String, pub dst_id: String }`.

- [ ] **Step 1: Write the failing tests.** `a_write_cite_becomes_a_cites_line_at_the_end_of_its_entry`; `two_cites_from_one_entry_are_two_lines_in_a_fixed_order` (Review Focus 3); `the_same_cite_twice_is_one_line`; `a_cite_whose_line_the_entry_holds_is_already_exported`; `a_cite_of_an_entry_the_text_does_not_define_is_unrecoverable`; `a_cite_whose_destination_has_no_form_is_unrecoverable`; `the_plan_of_the_committed_export_writes_nothing` (fixed point); in `derived/build.rs` tests or a cutover e2e: the exported line builds a `cites` edge whose line lies inside the entry's span.
- [ ] **Step 2: Run** `… cutover::` — fail.
- [ ] **Step 3: Implement R4.** The tally still counts rows (`plan_write_cites` makes one item per row).
- [ ] **Step 4: Run** `… cutover::`; clippy.
- [ ] **Step 5: Commit** `feat(cutover): a write-origin entry citation becomes a Cites line in its entry (D12 (3), E7a R4)`.

### Task 4: `export` deletes a stale derived index

**Files:**
- Modify: `src/cli/cutover.rs` (the refusal at `:929`, its test at `:920-935`, the check near `:1452`, `:1496`, `:2365`; the `cutover` help text in the CLI definition)
- Test: `src/cli/cutover.rs` tests

**Interfaces:**
- Consumes: none.
- Produces: the report line of R5.

- [ ] **Step 1: Write the failing tests.** Rewrite the refusal test as `export_deletes_a_stale_derived_index_and_says_so` (`derived.db`, `derived.db-wal`, `derived.db-shm` deleted; the stdout line of R5; the export ran; exit 0); keep `a_derived_db_beside_the_old_catalog_stops_nothing`; add `export_refuses_a_link_at_the_derived_index_and_deletes_nothing` (Review Focus 4; also a directory, and a tracked file); `export_deletes_nothing_when_another_precondition_fails` (a held project write lock: the file stays).
- [ ] **Step 2: Run** `… cli::cutover` — fail.
- [ ] **Step 3: Implement R5.** The help text says that `export` deletes a stale `.codescout/derived.db` and that `build` makes it again.
- [ ] **Step 4: Run** `… cli::cutover`; clippy.
- [ ] **Step 5: Commit** `feat(cutover): export deletes a stale derived index instead of refusing (D12 (5), E7a R5)`.

### Task 5: The dry run on codescout, recorded

**Files:**
- Create: `docs/research/data/2026-11-24-e7a-cutover-dry-run.txt`
- Modify: `.codescout/memories/artifact-identity-state.md` (state line for E7a)

- [ ] **Step 1: Build** the branch binary in the worktree (`scripts/with-slot.sh cargo build --release`), never `scripts/rb.sh`.
- [ ] **Step 2: Snapshot** the old catalog: `sqlite3 -readonly ~/.local/share/librarian/catalog.db ".backup /dev/shm/catalog-e7a.db"` (the live file has a `-wal`; `plan` refuses it).
- [ ] **Step 3: Run** `<worktree>/target/release/codescout cutover plan --project /home/marius/work/claude/codescout --old-db /dev/shm/catalog-e7a.db` and its `--json` form, with `HEAD` of the main checkout. Expected: exit 0; no `frozen:` reason on any params_entry, augmentation_shape, event, observation or manual_link item; every `frozen:` reason left is on a rename or citation item; write_cite has no `skipped` item.
- [ ] **Step 4: Record** the Outcomes table, the Reasons of every class and the `## Edited files that code reads` list in the data file, next to the 2026-11-24 baseline from D12 (params_entry 104/18/423, events 27, observations 24, manual_link 5/5, write_cite 13 skipped). Name the binary's commit and the snapshot time. Delete `/dev/shm/catalog-e7a.db`.
- [ ] **Step 5: Commit** the data file and the memory line by pathspec: `docs(research): E7a cutover dry run on codescout after D12`.

---

## Self-review (controller, 2026-11-24)

- Spec coverage: store-boundary rows touched by D12: ledger params (Task 1 unfreezes), shapes (Task 1), notes and observations (Task 2), write cites (Task 3), manual links (Task 1); Cutover step 4 order (Task 4). Renames and citations keep their rules except the freeze split (Task 1).
- Not here: runtime verbs that still write the old catalog, the overlay, the guard, the migration run over the 70 roots, deletion — later plans of the series.
- Open risk recorded, not decided: R3 drops `single_writer` as a requirement; a guide or skill outside `src/` that tells agents to set the flag goes stale (claude-plugins was not searched).
