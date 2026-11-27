# Artifact identity Plan E7e-1: a read never falls back to the old catalog Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In production, no read answers from the old catalog. A read on a checkout that has not opted in refuses with the line to commit. A read over an umbrella skips the members that have not opted in and says so. `doctor`, `status` and `reindex` report the state instead of reading rows.

**Architecture:** One function, `derived_checkout_for_read`, is the read twin of `derived_checkout_for_write`: both build their refusal from one place. Task 1 adds it and wires every read verb's entry to it. Task 2 turns the umbrella rule from "send the whole call to the old catalog" into "skip and report". Task 3 changes the three reporting verbs. Task 4 fixes the text. Task 5 integrates. The old arms stay in the code: only a context built with `DerivedSource::Absent` (tests) reaches them, and E7e-5 deletes them with the tests that exercise them.

**Tech Stack:** Rust (`src/librarian/tools/`), `cargo test --lib`, `scripts/with-slot.sh`, `./scripts/gate.sh --check`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ *Cutover*: "the read flip"; § *Tools that change meaning*) and the ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md` ("one code path per verb; no opt-in gate"; a layer that reads the catalog when the index lacks a fact is rejected).

## Status (2026-11-27)

Written with the operator, who chose on 2026-11-27: reads never read the old catalog; an umbrella read skips members that have not opted in and says so. Not started. Follows E7d on `experiments` at `9a54dd919`. Built by subagents in the worktree `.worktrees/e7b2-params-refusal-20261125` (branch `feat/e7b2-params-refusal-20261125`): fast-forward it to `experiments` first. The series after this plan, each plan written after the previous lands: E7e-2 (`get` without old reads: observations, params, `commits`, hex id), E7e-3 (`context` derived only), E7e-4 (`refresh`/`gather`, `legibility_scan`, `audit_doc_refs` on files and sidecars), E7e-5 (delete the old arms, the overlay read side and the tests of them), then E8.

## Global Constraints

- No backward compatibility (D11). A refusal replaces a fall back to the old catalog.
- A refusal is a `LibrarianRecoverableError`, returned before any read of the old catalog. No refusal names an absolute path. Refusal text, one line, three parts: what, why, where instead. A negative result names the scope it examined ([adr](../../boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md)).
- Stays, and is not touched except where a task says so: every old arm and every test on `DerivedSource::Absent` (E7e-5 deletes them); `ensure_old_row`, `refresh_old_row_if_present`, `row_upkeep.rs` and the typed writers' old rows (E8); the read side of the worktree overlay (`shadow_main_pairs`, `session_shadow_pairs`, `overlay_exclusions`, `exclude_worktrees`; E7e-5); `opted_in`, `IGNORE_LINE`, `derived_checkout_for_write`; `DerivedSource` itself.
- No new tool, parameter, environment variable or guide. One model, one method. Text that changes touches the four prompt surfaces: run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`, and bump `ONBOARDING_VERSION` only if `builders.rs` or the onboarding slice changes.
- Agent-facing text is English and states the current situation only: no "was removed", "formerly", "no longer", "still". Every factual sentence is read against the code before it is written; write the minimum the code proves.
- A new test never uses `DerivedSource::Absent`; its fixture is `testfixture::derived_ctx` (an opted-in checkout) or a context built with `with_derived_reads` over a checkout without the committed line.
- Read `docs/conventions/testing-discipline.md` before a test that pins a known defect. Never write the machine-wide catalog from a test or a script.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`. `cargo clippy --all-targets -- -D warnings` before each commit, default features and once with `--no-default-features`. The full `./scripts/gate.sh --check` runs once, at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached --name-only --no-renames` first; never `--no-verify`, never `git add -f`; never stage `Cargo.lock`. Trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Nothing is pushed without the operator's word.
- Every codescout call of an implementer passes `workspace="<abs path of its worktree>"`.

## Measured inputs (2026-11-27, `57e283411`; re-measure before you start)

- `derived_checkout(ctx)` (`tools/mod.rs:186`): `None` unless `ctx.derived == Checkout`, a project exists and `opted_in(git_root)`; otherwise the call reads the old catalog. `derived_checkout_for_write` (`mod.rs:680`) refuses with the text "this checkout has not opted in to the derived index, and `doc` writes go to its files and its derived index; commit the line `/.codescout/derived.db*` in `.gitignore`, then repeat the call". `derived_checkout_for_semantic` (`mod.rs:706`) reads a git error as the old path.
- Production contexts are always `Checkout` (`librarian/mod.rs:580`, `cli/mod.rs:202`); tests default to `Absent` (`mod.rs:275`).
- Read entry points that choose by `derived_checkout`: `find.rs` (967, 984, 1002), `get_derived.rs:165`, `derived_read.rs:48` (serves `state_at`, `graph`, `timeline`), `context.rs:690`, `link_scan/mod.rs:327`, `workspace_state_at.rs` (122, 131, 135), `refresh.rs:43`, `legibility_scan/mod.rs:463` and `audit_doc_refs/mod.rs` (660, 1196) through `tracker_row`, `doc_ref.rs` (125, 219), `status.rs:62`, `doctor/population.rs` (578, 736, 780), `reindex.rs` (493, 897) and `reindex_derived.rs:512`.
- Umbrella rule today: `scope::derived_members` (`scope.rs:437`) returns `Members { checkouts, not_opted_in, no_git }`. `find.rs:998-1006` and `workspace_state_at.rs:135-143` send the whole call to the old catalog when `not_opted_in` is non-empty; `mark_old_catalog` (`find_derived.rs:274-290`) sets `hints.scope_store = "old_catalog"`, `hints.not_opted_in` and `hints.not_opted_in_hint`.
- This machine (`~/.config/librarian/workspace.toml`, `git show HEAD:.gitignore`): two umbrellas, `codescout-ecosystem` (5 repos) and `eduplanner` (5 repos). Only `codescout` has committed the line; 9 of the 10 members have not, and 3 other listed paths have no git.
- Tests: about 380 test contexts default to `Absent`; derived tests are the `*_derived_tests.rs` files. Hot-view and doctor tests with a checkout that has not opted in (`find_derived_tests`, `doctor/derived_tests.rs`, `workspace_state_at` tests named `*not_opted_in*`) assert the old-catalog fall back and change in Tasks 2 and 3.
- Text that names the fall back: `src/prompts/guides/librarian.md` 182-186 (`old_catalog` source, "rows kept"), 245-247, 273, 288; `librarian-runtime.md` 26, 38 (pinned by `src/prompts/mod.rs` 4303-4341); `adapter.rs` 1066-1088 and 2538-2573 ("SERVED: n derived / n old catalog").

## Rulings

- **R1 (operator, 2026-11-27).** A read never reads the old catalog; an umbrella read skips members that have not opted in and reports them. Cost if wrong: a repository that has not committed the line cannot be read by `codescout` until it does; 9 of this machine's 10 umbrella members are in that state, so `scope=umbrella|all` answers about `codescout` alone until they opt in.
- **R2 (controller's call).** On a single checkout that has not opted in, every read verb except `doctor`, `status` and `reindex` refuses with one line: what (this checkout has not opted in), why (reads come from its derived index), where instead (commit the line `/.codescout/derived.db*` in `.gitignore`, then repeat the call). `doctor`, `status` and `reindex` report it (Task 3) because their job is to tell the operator what to do. Cost if wrong: a `doc get` in a repository that has not opted in fails where it used to answer from old rows.
- **R3 (controller's call).** The refusal sits at each verb's entry, before the old arm. The old arm stays in the code and runs only for `DerivedSource::Absent`, which no production context has; E7e-5 deletes the arm and its tests together. Cost if wrong: about 640 tests exercise code that production never reaches until E7e-5.
- **R4 (controller's call).** A git error while reading the opt-in (`derived_checkout_for_semantic` reads it as the old path today) is a refusal that names no absolute path, as `derived_checkout` already makes it. Cost if wrong: a semantic `find` on a checkout whose `HEAD` git cannot read refuses where it fell back.
- **R5 (controller's call).** The umbrella skip rule applies to `find` (every mode, semantic included) and `workspace_state_at`. `link_scan` stays project-scoped on the derived arm and refuses other scopes as it does. A skipped member is named in `hints.not_opted_in` and the response is not marked `partial`; `hints.scope_store` is absent on the derived path (nothing sets it). When every member of the scope has not opted in, the call refuses as R2. Cost if wrong: an agent that reads "answered" off an umbrella response misses that members are absent unless it reads the hint.

## Review Focus

1. A read verb on a checkout without the committed line: every verb of the list in Measured inputs refuses with the R2 text; none reads `catalog.db` (Task 1).
2. An umbrella of three members, one without the line: `find` and `workspace_state_at` answer from the two opted-in members and name the third; with all three unopted they refuse (Task 2).
3. A checkout whose `HEAD` is unborn or whose `.gitignore` is not UTF-8: refusal, not a panic and not the old catalog (Task 1).
4. `doctor`, `status` and `reindex` on a checkout that has not opted in: a report that names the line to commit, no row check, no old phase (Task 3).
5. The write twin is untouched: a write refusal and a read refusal share one builder and differ only in the verb (Task 1).

## Task 1: the read refusal and its call sites

**Files:** modify `tools/mod.rs` (new function, shared text builder), `find.rs`, `get_derived.rs`, `derived_read.rs`, `context.rs`, `link_scan/mod.rs`, `workspace_state_at.rs`, `refresh.rs`, `tracker_row` callers (`legibility_scan/mod.rs`, `audit_doc_refs/mod.rs`), `doc_ref.rs`, tests in `*_derived_tests.rs`.

**Interfaces:** Produces `pub(crate) fn derived_checkout_for_read(ctx: &ToolContext) -> Result<Option<&CurrentProject>>`: `Ok(Some(project))` when the context reads derived and the checkout has opted in; `Ok(None)` when `ctx.derived == Absent` (tests) or there is no project (no refusal: the caller keeps its own no-project handling); `Err(LibrarianRecoverableError)` when `ctx.derived == Checkout`, a project exists and the checkout has not opted in. One private builder gives both this refusal and the write refusal their text.

- [ ] **Step 1: Write the failing tests** (in a new `read_gate_tests.rs`, registered next to `write_guard_tests`): `a_read_on_a_checkout_that_has_not_opted_in_refuses_for_every_read_verb` (a context built with `with_derived_reads` over a git checkout without the line; for each verb in a table of `find`, `get`, `context`, `state_at`, `graph`, `timeline`, `link_scan`, `workspace_state_at`, `refresh`, `gather`: the call returns the refusal, the text contains the line `/.codescout/derived.db*`, and a trigger or counter proves the old catalog was not queried: seed one `artifact` row and assert the response names no document), `the_refusal_names_no_absolute_path`, `an_unborn_head_refuses_instead_of_reading_the_old_catalog` and `a_checkout_with_the_line_still_answers`. A guard test pins the table against the read verbs the code exposes (as `write_guard_tests.rs` pins writers: a new read verb absent from the table fails). Run `cargo test --lib read_gate`: FAIL.
- [ ] **Step 2: Implement** `derived_checkout_for_read` and wire each verb's entry to it, before its old arm. Convert the `derived_checkout(ctx)?` calls that choose an arm into the new function where the `None` branch would read the old catalog. Run the tests of Step 1: PASS. Run the filters `find get context link_scan workspace_state_at state_at refresh doc_ref`: tests that built a `Checkout` context over a checkout without the line and expected old rows change to the refusal; list each in the report with the behaviour it pinned.
- [ ] **Step 3: Commit** by pathspec.

## Task 2: the umbrella skip rule

**Files:** modify `find.rs` (998-1006 and the semantic umbrella arm), `workspace_state_at.rs` (135-143), `find_derived.rs` (`mark_old_catalog` becomes `mark_skipped_members`), `scope.rs` if `Members` needs a helper; tests in `find_derived_tests.rs`, `workspace_state_at` tests.

**Interfaces:** Produces `mark_skipped_members(response: &mut Value, names: &[String], no_git: &[String])`: sets `hints.not_opted_in` (names) and, when `no_git` is non-empty, `hints.not_opted_in_hint` (one line naming the members and `git init`); never sets `hints.scope_store = "old_catalog"` and never sets `partial`.

- [ ] **Step 1: Write the failing tests:** `an_umbrella_find_skips_a_member_that_has_not_opted_in_and_names_it` (three members; one without the line; the page holds documents of the two others only, `hints.not_opted_in` names the third, `hints.scope_store` is absent), the same for a semantic `find` and for `workspace_state_at`, `an_umbrella_of_unopted_members_refuses` and `a_member_with_no_git_is_named_with_the_git_init_hint`. FAIL first.
- [ ] **Step 2: Implement.** Pass `members.checkouts` (already the opted-in set) to `derived_page_scoped`, `semantic_members` and `derived_members_state`; refuse as R2 when `checkouts` is empty. Replace `mark_old_catalog` and update its two callers. Run the filters `find workspace_state_at scope`: PASS. Tests that asserted `scope_store = "old_catalog"` change; list each.
- [ ] **Step 3: Commit** by pathspec.

## Task 3: `doctor`, `status` and `reindex` report the state

**Files:** modify `doctor/population.rs` (`opt_in_state`, the `OldCatalog` arm), `doctor.rs` (the `OldPath` branch), `status.rs`, `reindex.rs` (old phase), `reindex_derived.rs`; tests in `doctor/derived_tests.rs`, `reindex` tests.

- [ ] **Step 1: Write the failing tests:** `doctor_on_a_checkout_that_has_not_opted_in_reports_the_line_to_commit_and_runs_no_row_check` (the report has a `not_opted_in` entry whose remedy names the line and the report holds no `is_row_upkeep` check), `status_names_a_checkout_that_has_not_opted_in`, `reindex_on_a_checkout_that_has_not_opted_in_refuses_and_runs_no_old_phase`. FAIL first.
- [ ] **Step 2: Implement.** Reuse the `summary.served` shape (`{member, source}`) with a new `source: "not_opted_in"` plus one remedy line; delete nothing of the old `OldPath` scans (E7e-5). Run `cargo test --lib doctor status reindex`: PASS; tests asserting `source: "old_catalog"` change; list each.
- [ ] **Step 3: Commit** by pathspec.

## Task 4: text

**Files:** the list under "Text that names the fall back" in Measured inputs, and the pin test at `src/prompts/mod.rs` 4303-4341.

- [ ] **Step 1: Write the failing pin:** `no_guide_says_a_read_falls_back_to_the_old_catalog`: no guide, tool description or schema text contains `old_catalog` as a source a call can report, `rows kept` or `mixed umbrella`. FAIL first (or by mutation, said in the report).
- [ ] **Step 2: Implement.** Rewrite the guide lines and the adapter's "SERVED" text to the new rule: a read comes from the derived index; members that have not opted in are named in `hints.not_opted_in`; a checkout that has not opted in refuses with the line to commit. Every sentence is read against the code of Tasks 1 to 3; the report lists each new sentence with the code line that proves it. Run `cargo test --lib prompts adapter` and `server::tests::every_observed`; re-measure and state any floor that moves.
- [ ] **Step 3: Commit** by pathspec.

## Task 5: integrate

- [ ] Merge `experiments` into the branch; run `./scripts/gate.sh --check` once, in the background; whole-branch Opus review (reconnaissance and architecture-snow-lion); one fix wave; then wait for the operator's word and follow `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`*. Update the STATE paragraph of `.codescout/memories/artifact-identity-state.md`, file the carried items, delete this plan's SDD workspace, and write the E7e-2 plan with the operator, starting from a measurement of where `get` reads augmentation params today.
