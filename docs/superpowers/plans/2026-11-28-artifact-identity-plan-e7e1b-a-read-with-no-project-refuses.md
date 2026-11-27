# Artifact identity plan E7e-1b: a read with no project refuses

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A librarian read in a Checkout context with no current project refuses before any old-catalog read, at every scope, with one line that says how to start from a project. After this plan no read of a Checkout context reads the old catalog unless it comes from a checkout that has opted in; the old arms are reached by `DerivedSource::Absent` test contexts only.

**Architecture:** `derived_checkout_for_read` (`src/librarian/tools/mod.rs:714`) today returns `Ok(None)` for "no project" and each caller keeps its own old arm. It now returns the refusal for `ctx.derived == Checkout && ctx.current_project.is_none()`, built from the text the write door already holds (`derived_checkout_for_write`, `mod.rs:~689`). The verbs whose gate runs only at project/repo scope (`find`, `workspace_state_at`, `context`, `list_stale`) must reach the door before `resolve_scope` widens `project`/`repo` to `all` (`scope.rs:84-116`) and before `derived_members` (`scope.rs:438`) returns `None`.

**Tech Stack:** Rust (`src/librarian/tools/`), the guard-table tests of `read_gate_tests.rs`, the guide `librarian.md`.

**Spec:** the operator decision of 2026-11-28, recorded in `.codescout/memories/artifact-identity-state.md` ("A read with no current project refuses"), and `docs/superpowers/plans/2026-11-27-artifact-identity-plan-e7e1-reads-never-fall-back-to-the-old-catalog.md` (E7e-1, merged at `d199eff07`), whose final review ledgered this case as F3 and Task 2 I3.

## Global Constraints

- **Operator decision (binding):** no workspace-wide read on the derived index, no old-catalog fall back. Hex-id reads with no project refuse through the same door; E7e-2 decides what a hex id means.
- **IRON LAW** (`CLAUDE.md`): one model, one text per situation; the refusal is one line, names no absolute path, ends with what to do and "repeat the call".
- `doctor`, `status`, `reindex` and `audit_log` are not gated: they report the state. Their no-project behaviour does not change.
- `DerivedSource::Absent` contexts keep every old arm. No test is moved to `Absent` to dodge the refusal unless its subject is the old arm; each such test is listed in the report with what it pinned.
- Agent-facing text states the current situation only. The `librarian.md` section stays within its 2500-byte cap; delete a clause you cannot prove instead of rewording it.
- Subagents pass `workspace=<worktree>` on every codescout call. Commit by pathspec with the trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`; never commit `Cargo.lock`.

## Measured inputs (2026-11-28, `experiments` at `b9190a04b`; re-measure at the bytes)

- `derived_checkout` (`mod.rs:187`, `:193`) returns `Ok(None)` when `ctx.current_project` is `None`; `derived_checkout_for_read` (`mod.rs:714-724`) refuses only when `ctx.current_project.is_some()`.
- The write door already refuses with no project: "no project is active, so there is no checkout for this `doc` write; run it in a project (activate one, or pass `workspace=<repository>`), then repeat the call"; test `write_guard_tests.rs::a_write_with_no_project_is_refused` pins it (contains "no project" and "workspace", not the ignore line, one line).
- `resolve_scope` (`scope.rs:84-116`) widens `project`/`repo` to `all` with `scope_fallback` when no project is active. `members_of` (`scope.rs:341-432`) calls `require(current, "all")` for `All`/`Umbrella`, so the derived path has no workspace-wide scope. `derived_members` (`scope.rs:438-446`) returns `None` with no project.
- Reads that use the door or `derived_members` and read `ctx.current_project`: `find.rs:836,859`, `workspace_state_at.rs:126,136`, `context.rs:621`, `refresh_stale.rs:33`, `find_derived.rs:352`, `find_semantic_derived.rs:161`, `get_table.rs:115`, `derived_read.rs:125`, `doc_ref.rs:127,190`, `reindex_derived.rs:512,522`. The guard table of `read_gate_tests.rs` holds the 13 gated verbs.
- `ToolContext::current_project` is `None` when the cwd lies outside every configured workspace root (`mod.rs:99-101`). How often production sessions start there is not measured.

## Review Focus

1. No gated read answers from the old catalog with no project at ANY scope, including `scope=all` and a `project`/`repo` request widened to `all`.
2. `link_scan write=true` with no project writes no old `cites` edge; `tracker_design` lists no old-catalog tracker.
3. `doctor`, `status`, `reindex` (its own no-project refusal at `reindex.rs:396` stays), `audit_log` with no project behave as before.
4. A CLI call outside a project (`codescout doc find …` from a directory outside every root): the remedy words are true for the CLI too. Check at the bytes that `workspace=<repository>` is an argument the CLI accepts; if it is not, say what is.
5. A refusal placed after a catalog read in any gated verb goes red (the table drops the catalog tables, as `every_gated_read_refuses_before_it_touches_the_old_catalog` does).

---

### Task 1: the read door refuses with no project

**Files:**
- Modify: `src/librarian/tools/mod.rs` (`derived_checkout_for_read`; one shared no-project text builder used by the read and the write door), `scope.rs` / `find.rs` / `workspace_state_at.rs` / `context.rs` / `refresh_stale.rs` only where a gate sits after scope resolution or only at project/repo scope.
- Modify: `src/prompts/guides/librarian.md` (one clause), tests in `read_gate_tests.rs`, `write_guard_tests.rs`, and the tests that built a Checkout context with no project and expected an old-catalog answer (measure how many first; list each in the report).

**Interfaces:**
- Produces: `derived_checkout_for_read(ctx) -> Result<Option<&CurrentProject>>` with `Ok(None)` only for `DerivedSource::Absent`; `Err(LibrarianRecoverableError)` for Checkout with no project (new) and for Checkout with a project that has not opted in (unchanged). A private `no_project_refusal(what: &str) -> String` shared with `derived_checkout_for_write`; the write text stays byte-identical.

- [ ] **Step 1: Write the failing tests.** `a_read_with_no_project_is_refused` (door level, mirrors `a_write_with_no_project_is_refused`: "no project", "workspace", not the ignore line, one line, no absolute path); `every_gated_read_refuses_with_no_project_before_it_touches_the_old_catalog` (the 13 verbs of the table, Checkout context, no project, every catalog table dropped, so a catalog read before the refusal fails with "no such table"); `an_umbrella_find_and_workspace_state_at_with_no_project_refuse` (scope `all`, and `project` widened to `all`); `link_scan_write_true_with_no_project_writes_no_old_edge`; `doctor_status_and_reindex_with_no_project_are_not_gated`; `an_absent_context_with_no_project_still_answers_from_the_old_arm`. FAIL first (show RED).
- [ ] **Step 2: Implement.** Change `derived_checkout_for_read` as in Interfaces. Where a verb gates only at project/repo scope or resolves scope first, call the door first so the refusal comes before `resolve_scope` widens and before `derived_members` returns `None`. Re-measure the entry points above and report them. Prove each new test bites with one mutation (e.g. return `Ok(None)` for no project; move one gate after a catalog read), restore afterwards.
- [ ] **Step 3: Text.** Add one clause to the `librarian.md` guide sentence that lists the refusals ("with no project every read is refused"), only as far as the guard table proves it; keep the section within its cap; re-run `no_guide_says_a_read_falls_back_to_the_old_catalog`.
- [ ] **Step 4: Run** `cargo test --lib -- read_gate write_guard find workspace_state_at context refresh doc_ref link_scan prompts adapter guide`, `cargo test --no-fail-fast --tests`, `./bundled/fmt-mine.sh --check`, clippy `-D warnings` with default features and `--no-default-features`. Expected: no failure except a failure the report shows comes from `experiments` (name it). **Commit** by pathspec.

### Task 2: integrate

- [ ] Whole-branch Opus review (reconnaissance; `buddy:architecture-snow-lion` for the door), one fix wave, a scoped re-review; then follow `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`* on the operator's word. After the merge: update the STATE paragraph of `.codescout/memories/artifact-identity-state.md` (E7e-1b done; the F3 carry is closed) and write the E7e-2 plan with the operator, starting from a measurement of where `get` reads augmentation params.
