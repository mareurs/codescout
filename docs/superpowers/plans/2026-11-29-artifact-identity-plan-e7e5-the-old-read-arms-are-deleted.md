# E7e-5: the old read arms are deleted Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** No read verb of the librarian can read the old catalog. `DerivedSource::Absent` and `DerivedScope::Absent` do not exist, every `ToolContext` reads the derived index, and a refusal that a write or cite door must recognise is a typed value, not a message.

**Architecture:** Delete verb by verb with the tests of each arm, keep `Absent` alive until the last task so every commit compiles and passes alone, then remove the variants and flip the test default to `Checkout` in one finishing task. The type system then forbids the old path. Task 2 adds one transitional `Err` helper for the `Ok(None)` case, which Task 6 deletes.

**Tech Stack:** Rust (`src/librarian/`), SQLite derived index, markdown guides.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (D11: derived index only, no backward compatibility) and the operator's decisions of 2026-11-29 in Global Constraints. Series state: memory `artifact-identity-state`. Survey (verified at the bytes on `experiments` `43d6fb7e6`): the tables below are a scout's inventory; **re-verify every site by grep before you delete it.** Every `file:line` is a pointer, not a promise.

## Global Constraints

- Operator, 2026-11-29: (1) a test with a `Checkout` twin is deleted; a test that pins behaviour with no twin is ported to a `Checkout` context. (2) `src/cli/derive_shadow.rs`, `src/librarian/derived/diff.rs`, `src/librarian/derived/old_catalog.rs` and `src/librarian/cutover/*` stay until E8. (3) The test default becomes `Checkout`; `DerivedSource::Absent` is deleted. (4) `doctor` with no current project refuses in one line, like every other read since E7e-1b; the `DerivedChecks::OldPath` scan goes. (5) A member whose index is pending, failed or unreadable is named in `served` with its state and gets no row check; it is never read from the old catalog; `DocSource::Old` goes.
- Stays until E8 (do not touch except where a task says so): the old catalog writers (`ensure_old_row`, `refresh_old_row_if_present`, `old_rows_maintained`, `row_upkeep.rs`, the reindex old phase), `AUGMENTATION_COLUMNS`, `row_from_sql`, `audit_doc_refs` and its `old_ids`, `tracker_design`'s `augmentation::list_all_ids` walk, `get`'s `observations::list_for_artifact` / `augmentation::get` / `commits::*`, `status` reindex-progress rows, the `find` `augmented` filter (`augmentation::list_all_ids`). These read old rows that have no derived home yet.
- Not a read arm, keep: `ReplayedState`, the `LOG_*` / `NO_ROW` notes, `id_aliases`, `node_of_section`, `assemble_entry_pack`, `scope_summary`, `more_beyond`, `FindingWindow`, `get_derived::LinkQuery`. `derived/diff.rs` has its own `Subject` enum: do not touch it.
- No backward compatibility (D11). Agent-facing text states the current situation only (`src/prompts/README.md`). CLAUDE.md IRON LAW applies to every refusal: one line, what, why, where instead; no absolute path.
- A deleted test is never silent. Every deleted or ported Absent test gets one ledger line in the task report: `deleted: twin <test name>` or `ported: <name>` or `deleted: contract <one line> pinned by <test name>`. A deleted test with no named twin is a finding for the reviewer.
- Run `cargo` only through `scripts/with-slot.sh`; `git checkout -- Cargo.lock` after cargo runs; commit by pathspec after staging the same paths (the commit hook refuses unstaged content). Refusal and hint text changes touch the prompt surfaces: run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`.

## Review Focus

- `doctor` with no current project: one-line refusal naming the remedy (set a project or pass `workspace=`), no old-catalog row read. Test it with a `Checkout` context that has `current_project: None`.
- `doctor` on an umbrella with one pending, one failed and one opted-in member: `served` names all three with their state, row checks ran for the opted-in member only, and nothing reads `cat.conn` for the other two.
- `find` with `mode=semantic` and no vector store, `context topic=` likewise: the refusal "artifact semantic search backend unavailable" is still produced (the old arm was its only source), one line, same remedy.
- A hex id that names a row outside the checkout, passed to a write door as `id`, as `src_id` and as `dst_id`: the three texts are unchanged from E7e-2 after the typed refusal replaces the message match.
- A test deleted for a twin: mutate the derived arm (return empty) and name which surviving test goes red. Twinless Absent tests were roughly 250 (`reindex` old phase, `audit_log`, `old_row`, `link_dir`, `read_door_tests` overlay, `doctor` row scans) and are where a contract can vanish.

---

### Task 1: a typed refusal replaces message matching

**Files:**
- Modify: `src/librarian/tools/mod.rs` (`LibrarianRecoverableError` L46-49 and its constructors), `src/librarian/tools/write_target.rs` (L302-330, the `is_the_calls_subject` / `a_field_that_is_not_the_subject_cannot_name_it` pair and their callers), `src/librarian/tools/append_entry_derived.rs` (~L145 `cite_by_id`), the producers of `hex_not_held_where_instead()` and `HEX_NOT_IN_INDEX` (grep them: `resolver.rs`, `read_refusal` builders), and the tests that pin the three texts (`write_target.rs` ~L700-760).
- Test: the existing tests of those texts, plus the two new ones below.

**Interfaces:**
- Consumes: none.
- Produces: `pub enum RefusalKind { HexNotHeld, HexNotInIndex }` in `tools/mod.rs`; `LibrarianRecoverableError { message: String, hint: Option<String>, kind: Option<RefusalKind> }` with a `with_kind(self, RefusalKind) -> Self` builder; `RefusalKind` is `Copy + Eq + Debug`. `enum FieldRole { Subject, Reference }` in `write_target.rs`; the caller passes the role, `a_field_that_is_not_the_subject_cannot_name_it(field, role, id, e)` no longer inspects the field name. Refusal texts stay byte-identical.

- [ ] **Step 1: RED.** Write `a_hex_refusal_is_recognised_by_its_kind_not_its_text` (build the refusal, change its `message` to different words, keep `kind`: the door still rewrites it) and `a_field_role_not_a_field_name_decides_the_subject` (a field named `id` passed with `FieldRole::Reference` is rewritten; a field named `dst_id` with `FieldRole::Subject` is not). Run both red.
- [ ] **Step 2: Implement.** Add `kind` and the enum; set it where the two hex refusals are built; match on `refusal.kind` in the two doors; derive the role at each call site from the field the site already knows it is resolving (`id`, `src_id` are `Subject`; `dst_id`, `event.also_mutates[i]`, `event.payload.target_artifact_id` are `Reference`). Fix every `LibrarianRecoverableError { .. }` struct literal the new field breaks (`kind: None` or `..refusal`). Delete `is_the_calls_subject`.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib -- librarian::tools` PASS; the E7e-2 text tests are unchanged.
- [ ] **Step 4: Mutation.** In the door, ignore `kind` and match nothing: both new tests go red. Restore. Clippy (default and `--no-default-features`), `fmt-mine --check`. Commit.

### Task 2: the point readers

**Files:**
- Modify: `src/librarian/tools/derived_read.rs` (`Read::OldCatalog`, `with_subject` L47-49), `get_derived.rs` (`Subject::OldCatalog` L166), `get.rs` (`call` L335-992: the interleaved old reads at ~404-408, 452-516, 520-545, 566-580, 608-621), `graph.rs` (`old_graph` L184-300), `state_at.rs` (`old_state_at` L226-294, `resolve_cutoff_ts`, `replay_state_at` after Task 3), `timeline.rs` (`old_page` L126-193), `workspace_state_at.rs` (L123-330: the `if ctx.derived == Checkout` wrapper and the fall-through to `old_state_at`), `doc_ref.rs` (`resolve_doc_refs` L127, `resolve_one` L180-229, `key_use_of` L168), `catalog/cite_text.rs` (`document_id_of`, `document_id_of_with_remedy`), `catalog/old_row.rs` (`ROWS_STOPPED_REMEDY` L375).
- Test: delete the Absent tests of these arms (about 57 in `get.rs`, 25 `get_table`, 23 `doc_ref`, ~20 in graph/timeline/state_at), by the triage rule.

**Interfaces:**
- Consumes: Task 1 changes nothing here.
- Produces: `pub(crate) fn derived_checkout_for_read(ctx) -> Result<Option<&CurrentProject>>` keeps its signature, and a new `pub(crate) fn require_derived_read(ctx) -> Result<&CurrentProject>` returns `Err` (a recoverable "this context does not read the derived index") for `Ok(None)`; the point readers call it. Task 6 deletes `require_derived_read` when `Ok(None)` cannot occur. `with_subject` returns the value itself, not `Read`. `workspace_state_at` has no fall-through arm.

- [ ] **Step 1: Re-verify.** For each site above, grep its callers. A helper whose only callers were the arm is deleted (`old_graph`, `old_state_at`, `old_page`, `resolve_one`, `key_use_of`, `document_id_of*`, `ROWS_STOPPED_REMEDY`, and `resolve_cutoff_ts` / `replay_state_at` once `workspace_state_at`'s old arm goes). `get.rs` is interleaved `Option` logic, not one arm: read it whole before cutting. `ReplayedState` and the `LOG_*` consts stay.
- [ ] **Step 2: RED.** Write `a_context_that_does_not_read_derived_refuses_a_point_read` (an `Absent` context: `get`, `graph`, `state_at`, `timeline` each return the one-line recoverable error from `require_derived_read`, none reads the old catalog). Run it red.
- [ ] **Step 3: Delete the arms and their Absent tests together,** one verb per commit if the diff passes ~800 lines. Triage every deleted test and ledger it. Run `cargo test --lib -- librarian::tools::get librarian::tools::graph librarian::tools::state_at librarian::tools::timeline librarian::tools::doc_ref librarian::tools::workspace_state_at` PASS.
- [ ] **Step 4: Mutation.** Make one derived arm return empty for `graph`; name the surviving test that goes red. Restore. Clippy, fmt. Commit.

### Task 3: find, context and the worktree overlay read side

**Files:**
- Modify: `src/librarian/tools/find.rs` (`call` L785-1762: forced `Absent` L846-852; `Absent` arm L867; `exclude_worktrees` L979-989; `derived_semantic=None` L1008-1012; old semantic path L1127-1170; `catalog_summary` fallback L1185-1195; `session_shadow_pairs` L1250-1253; old page L1266-1286 with `excluding_shadowed_twins` L542; overlay dedup L1296-1320; `build_hints` L250-537 old branches, `count_for_scope` L598, `count_deduped_main_ids` L568; `PageItem.derived` L82-90 becomes non-`Option`), `context.rs` (`call` L652-1110: the `Absent => {}` arm at L690 and the old body L691-1110; dead after: `load_slug`, `statement_node`, `last_appraisal`, `pack_entry_anchor`), `worktree.rs` (`shadow_main_pairs`, `session_shadow_pairs`, `overlay_exclusions`, `shadowed_main_ids`, `is_under_any`), `scope.rs` (`derived_members` L472-474, `derived_literal_all_members` L484-486: the `Absent -> Ok(None)` arms), `read_door_tests.rs` and the `seed_shadow` fixture.
- Test: about 47 Absent tests in `find.rs`, 36 in `read_door_tests.rs`, the `context` and `worktree.rs` ones.

**Interfaces:**
- Consumes: Task 2's `require_derived_read` where a verb needs the project.
- Produces: `PageItem.derived: DerivedFields` (not `Option`); no `exclude_worktrees` parameter anywhere; `semantic_backend_unavailable_refusal() -> anyhow::Error` in `find.rs`, the one source of the text "artifact semantic search backend unavailable ...", used by `find` and by `context topic=`.

- [ ] **Step 1: Re-verify.** Grep the callers of every helper listed. `scan_unindexed_md` and `count_disk_md` (find.rs L661, L711) were not verified as shared with the derived hints: check before deleting. A comment "shared with get.rs" on `shadow_main_pairs` is stale (only `find.rs` uses it).
- [ ] **Step 2: RED.** Write `find_semantic_without_a_vector_store_refuses_with_the_backend_text` and `context_topic_without_a_vector_store_refuses_with_the_backend_text` on a `Checkout` context whose `artifact_store` is `None`. They pass today through the old arm; write them first, then move the text into `semantic_backend_unavailable_refusal` and keep them green across the deletion.
- [ ] **Step 3: Delete** the arms, helpers and Absent tests by the triage rule. `read_door_tests.rs` overlay tests and `seed_shadow` are twinless: port the ones whose contract the derived arm still owes (a worktree row never shadows a main row in `find`), delete the rest with a named contract. Run `cargo test --lib -- librarian::tools::find librarian::tools::context librarian::tools::worktree librarian::tools::read_door_tests` PASS.
- [ ] **Step 4: Mutation.** Make `semantic_backend_unavailable_refusal` return `Ok`-shaped empty: both Step 2 tests go red. Restore. Clippy, fmt. Commit.

### Task 4: doctor

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (L880-910 the `OldPath` arm; L3834 `DocSource::Old`), `doctor/population.rs` (`DerivedChecks::OldPath` L495-499, `read_derived_checks` L747-757, `DocSource::Old` L157-166, `of_members` L175, the Pending/Failed old-catalog branches L104-113 and L725-735), `doctor/scope.rs` (L113 the widening of `Project` to `All`; L276 `docs: DocSource::Old`), the `base_at` test helper.
- Test: the 216 Absent doctor tests.

**Interfaces:**
- Consumes: `no_project_refusal` and `refuse_no_project` from `tools/mod.rs` (E7e-1b).
- Produces: `doctor` calls `refuse_no_project` before any read, so a call with no current project returns that one-line refusal; `Source::Pending { .. }` and `Source::Unreadable { .. }` (or the existing names the code uses: grep `Source::`) are members that `served` names with their state and that no scan reads; `DocSource` has only the derived variant (collapse the enum to the struct it wraps if one variant remains and nothing else needs the tag).

- [ ] **Step 1: Re-verify by running it.** A scout reported that `doctor`, `status` and `reindex` never call `refuse_no_project` and that doctor with no project runs the whole old-catalog scan in production. Confirm: call `doctor` on a `Checkout` context with `current_project: None`; record what it returns today. Ledger the finding as a `Ruling:` if it differs.
- [ ] **Step 2: RED.** Write `doctor_with_no_current_project_refuses_in_one_line` and `doctor_names_a_pending_and_a_failed_member_and_reads_none_of_their_rows` (an umbrella of three members, one pending, one failed, one opted in; assert `served` has three entries, `by_check` rows exist for one, and a poisoned old catalog for the other two is never opened). Run red.
- [ ] **Step 3: Implement** both decisions; delete `OldPath`, `DocSource::Old`, the fallthrough, and the old-catalog scans whose only reader was `OldPath`. The scans that read `cat.conn` rows in a `Tried` report (scans 1-24) stay if a derived-served member still runs them (E8 owns the rows): verify which, ledger the list. Triage the 216 tests by the rule; the doctor row-scan tests with no twin are ported to a `Checkout` context with a real opted-in checkout.
- [ ] **Step 4: Run** `cargo test --lib -- librarian::tools::doctor` PASS; `status` and `reindex` keep their no-project behaviour (controller's call: they report, they do not read; ledger it).
- [ ] **Step 5: Mutation.** Make `doctor` skip `refuse_no_project`: Step 2's first test goes red. Restore. Clippy, fmt. Commit.

### Task 5: the small verbs

**Files:**
- Modify: `src/librarian/tools/link_scan/mod.rs` (L328; old scanner L351-~1050; dead after: `finding` L90, `push_windowed` L139, `entry_dst_ref` L183, `attribute_entry_edge` L237, `rests_on_edge` L297; check `resolve.rs` callers before deleting, it is mirrored in `doctor.rs:3727`), `audit_doc_refs/mod.rs` (L661 `derived: Option`, L722 `legacy_id_lint`, L785: the `None` arm dies, `live_artifact_ids` stays), `status.rs` (L62-66 `Ok(None)=>None`, `assemble(.., Option<DerivedRows>)`, `base_at` L85), `legibility_scan/mod.rs` L37 and `tracker_design.rs` L502 (call shape only; the `augmentation::list_all_ids` walk stays), `reindex.rs` L308 (`unopted_targets` Absent guard; the `Ok(None) => None` at L987 is a legit not-opted-in arm, keep), `row_upkeep.rs` L28-30 (the first guard `ctx.derived != Checkout => true`), `artifact.rs` callers.
- Test: Absent tests of these (`reindex` 31-48, `audit_log`, `old_row`, `link_dir`). Writers' tests are ported to `Checkout`; they exercise old-row upkeep, which stays until E8.

**Interfaces:**
- Consumes: Task 2's `require_derived_read`.
- Produces: `status` assembles `DerivedRows` (not `Option`); `audit_doc_refs` and `link_scan` take `&CurrentProject`.

- [ ] **Step 1: Re-verify** callers of every helper named (grep).
- [ ] **Step 2: Delete** the arms and helpers; triage and port the tests. Where a test needs a git checkout with the ignore line, use the shared Checkout testkit builder (grep `with_derived_reads`).
- [ ] **Step 3: Run** `cargo test --lib -- librarian::tools::link_scan librarian::tools::audit_doc_refs librarian::tools::status librarian::tools::legibility_scan librarian::tools::tracker_design librarian::tools::reindex librarian::tools::row_upkeep` PASS.
- [ ] **Step 4: Mutation.** Make the derived `link_scan` report empty: name the surviving test that goes red. Restore. Clippy, fmt. Commit.

### Task 6: the types lose the old path

**Files:**
- Modify: `src/librarian/tools/mod.rs` (`DerivedSource` L156-161, `DerivedScope` L754-762, the default at L275, `derived_checkout` L189, `derived_checkout_for_read` L746-749, `derived_scope_for_read` L781-796, `refuse_no_project` L719, `unopted_session` L820, the Task 2 helper `require_derived_read`), `scope.rs` (`derived_members`, `derived_literal_all_members` return `Result<Members>` without `Option`), every caller of those, `src/librarian/mod.rs:580` (the one production literal), the testkit builder and its 81 `with_derived_reads` sites, the 8 test files that build an `Absent` literal, `write_guard_tests.rs:102`, adapter, preview, `cli/*` and `tests/*` tests that still run on `Absent`.
- Test: the remaining Absent tests, by the triage rule.

**Interfaces:**
- Consumes: Tasks 1-5. At the start of this task `rg "DerivedSource::Absent|DerivedScope::Absent"` in non-test code must be empty except the definitions; if not, an earlier task missed a site: fix it there, not here.
- Produces: `DerivedSource` has no `Absent` (collapse it: if one variant remains, delete the enum and the field, since production and tests are the same thing); `derived_checkout_for_read -> Result<&CurrentProject>`; `derived_scope_for_read -> Result<DerivedScope>` with `Checkout` and `Members` only; the test default context reads derived and its checkout has opted in (a temp git repo with `/.codescout/derived.db*` committed in `.gitignore`).

- [ ] **Step 1: Flip the default** in the testkit; run the library tests and list every failure. Each failure is a test that still assumed the old path: port it or delete it by the rule, never loosen an assertion. A test that fails on `Checkout` where its old-path twin passed is a possible derived-arm bug: report it as a finding before you change the test.
- [ ] **Step 2: Delete** the variants, the `Option` returns, `require_derived_read` and `with_derived_reads` (or keep it as a no-op for this one commit if the diff is too wide; then delete it in a follow-up commit within this task).
- [ ] **Step 3: Run** the full lib tests and the integration tests that built contexts: `scripts/with-slot.sh cargo test --lib` then `cargo test --test cli_call --test cli_doc --test doc_tool_refs`; PASS. Report the test count before and after, and the number deleted for a twin, ported, and deleted for a contract.
- [ ] **Step 4: Mutation.** Re-add `DerivedSource::Absent` to one production literal: the build must fail or a refusal test must go red. Restore. Clippy (default and `--no-default-features`), `fmt-mine --check`. Commit.

### Task 7: integrate

- [ ] **Step 1:** Rebase onto `experiments`; `git cherry -v` all `+`; read the delta for files this branch touched and run targeted tests if it moved outside them.
- [ ] **Step 2:** Run `./scripts/gate.sh` once on the rebased tip in the background. A red caused by `experiments` itself is proven by a baseline worktree of `experiments` alone, as in E7e-4.
- [ ] **Step 3:** Update the STATE paragraph of memory `artifact-identity-state` and `CHANGELOG.md` [Unreleased] (one entry: the old read arms and `DerivedSource::Absent` are gone; `doctor` with no project refuses). Do not merge: wait for the operator's word.

## Non-goals

- The old catalog writers, `AUGMENTATION_COLUMNS`, `row_from_sql`, the `params` column, `audit_doc_refs`, `doctor fix=` modes, the shadow diff, `cutover/*` (E8).
- `get`'s reads of observations, augmentation row and commit head; the `find` `augmented` filter; `tracker_design`'s walk; `status` progress rows (they read old rows that have no derived home: E8).
- `refuse_deleted_workflow` removal trigger and the `claude-plugins` fixes (E7e-4 follow-ups, release duty).
