# Artifact identity plan E7e-3: `context` reads the derived index only

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In a Checkout context, `librarian(action="context")` builds its whole pack from the derived index at every scope: candidate discovery, the pack rows, the entry anchor and its appraisals, and the augmentation shape. After this plan the only old-catalog reads left in a derived `context` are the live augmentation fields and the old ids, which the rest of the series owns (Non-goals).

**Architecture:** `context::call` (`src/librarian/tools/context.rs`) keeps its old body for `DerivedSource::Absent` and gains one derived arm, chosen once by a new `derived_scope_for_read` (`src/librarian/tools/mod.rs`) that replaces the four `matches!(scope, Scope::Project | Scope::Repo)` checks: `Checkout(project)` at `project`/`repo`, `Members(members)` at `umbrella`/`all`, `Absent` otherwise. The derived arm reuses what `find` already has: `derived_page` / `derived_page_scoped` (`find_derived.rs`) for the topic-substring and goal-tracker discovery with the same `FilterNode`s the old arm builds, `semantic_page` / `semantic_page_scoped` (`find_semantic_derived.rs`) for a topic with an embedder, `resolve_for_read` (`doc_ref.rs`) for a file-grain anchor, `edges_from` / `edges_to` (`derived/query.rs`) for its neighbours, and `events_of(…, ["reviewed"])` for appraisals. The pack rows come from `DocumentRow` (title, kind, status) and the file is read by its `rel_path` under the member's git root through the read door. One new query, `augmentation_shapes(conn) -> HashMap<String, AugmentationShape>` (`derived/query.rs`; `prompt`, `render_template`), feeds the live header. The worktree overlay (`shadowed_main_ids`, `overlay_exclusions`), the visibility cutoff and the `existing_ids` drop do not run on the derived arm.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/librarian/derived/query.rs`), the tests of `context_derived_tests.rs`, `find_derived_tests.rs` helpers.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (series spec), the ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`, and the series state in `.codescout/memories/artifact-identity-state.md` ("Still reading the old catalog in production": `context` at umbrella/all; "one `derived_scope_for_read` for the four repeated scope checks (E7e-3)").

## Global Constraints

- **Operator decisions (binding):** reads in a Checkout context never fall back to the old catalog (2026-11-27/28); no backward compatibility (D11, 2026-11-24); the operator chose Option 1 for E7e-3 on 2026-11-28 (one plan, live header fields stay on the old catalog until E7e-4).
- **IRON LAW** (`CLAUDE.md`): one model and one method per job. Reuse `find`'s derived page, semantic page, `Members`, `umbrella_refusal` and `mark_skipped_members`; add no second fan-out, no second filter compiler and no new refusal text except where a task names one.
- The response shape stays: `markdown`, `included_ids` (old ids, as `find`'s derived items carry), `overflow`, `scope`; at an umbrella scope the skipped members appear exactly as `find` reports them (`mark_skipped_members`). `derived_candidates_without_old_id` goes: the derived arm drops no hit for want of an old row.
- `DerivedSource::Absent` contexts keep every old arm byte for byte. A test moves to `Absent` only if its subject is the old arm; the report lists each with what it pinned.
- The entry anchor on the derived arm is `<key>:<token>`, the citation grammar's form (`[[key:F-1]]`); the old `<slug>:<local>` form stays for `Absent`. A `StatementNode.reference` is `<key>:<token>`.
- Agent-facing text states the current situation only. The `context` clauses of `src/prompts/guides/librarian.md` that this plan makes false are corrected; a clause you cannot prove from a test is deleted, not reworded; the section stays within its 2500-byte cap.
- Subagents pass `workspace=<worktree>` on every codescout call, run cargo only through `scripts/with-slot.sh`, commit by pathspec with the trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`, and never commit `Cargo.lock`.

## Measured inputs (2026-11-28, `experiments` at `50096a8de`; re-measure at the bytes)

- `context::call` (`context.rs:613-1136`): refuses no project (`refuse_no_project`), resolves scope with `UmbrellaPolicy::Literal`, and calls `derived_checkout_for_read` at `project`/`repo` only (634). Old reads: `gc::visibility_cutoff_ms` (660); `shadowed_main_ids` and `overlay_exclusions` (674); the derived semantic page at scope `project` only, then `existing_ids` against `artifact` (733); `semantic_find` on the old store otherwise (787); anchor neighbours `links::outgoing`/`incoming` (826-827); topic substring and goal trackers by old `find` (880, 926); the pack rows `SELECT … FROM artifact WHERE id IN` (942-955); `augmentation::get_batch` (986). Scope `umbrella`/`all` has no derived arm.
- `pack_entry_anchor` (294-587): `load_slug` reads `artifact.slug`; `entry_cite::outgoing_from_entry` and `entry_cite::incoming` read the old entry-cite tables; `last_appraisal` reads `events::timeline_for_artifact(…, ["reviewed"], …, 200)`; exposure counts distinct citing ledgers other than the anchor's own; `ATTESTATION_EXPOSURE_THRESHOLD` arms the tap.
- Derived equivalents: `DocumentRow` (`derived/query.rs:23-40`) holds `kind`, `status`, `title`, `tags`, `topic`; `derived_page` (`find_derived.rs:153`) matches a `FilterNode` per document (`document_json`) at `project`/`repo` and returns old ids; `derived_page_scoped` (322) fans out over `Members`; `semantic_page` (`find_semantic_derived.rs:88`) and `semantic_page_scoped` (149); `edges_from` / `edges_to` (`query.rs:424`, `448`; `EdgeRecord` has `kind` `file`/`entry`, `line`, `token`); `events_of` (327); `entry_sections` gives each entry's `heading_line`..`end_line`.
- `scope::members_of` (`scope.rs`) maps `Umbrella` and `All` to the umbrella's members (`umbrella_of`, which refuses without an umbrella). `context`'s `all` is literal (`UmbrellaPolicy::Literal`): every project of `workspace.toml`, umbrella or not. So `all` needs a member set over `ctx.workspace.roots`.
- The four scope checks: `context.rs:634`, `find.rs:841`, `find.rs:1017`, `refresh_stale.rs:30` (`find.rs:607` is an old-arm count, not one of them).
- The derived `augmentation` table (`derived/build.rs:2946`) holds `prompt` and `render_template` per `rel_path`; no production code reads it yet. The derived `augment` write still writes the old row too (`augment.rs`, `ensure_old_row`), so old and derived prompts agree today.
- Not measured: how often production calls pass an entry anchor, or call `context` at `umbrella`/`all`.

## Review Focus

1. A derived `context` at `project` reads no old-catalog table except the old ids and the live augmentation fields: a test drops every other catalog table first (`drop_every_table_but_artifact`-style guard, `read_gate_tests.rs`) and the call still answers.
2. A document the derived index holds and the old catalog does not (a file committed after the last old indexing) appears in the pack with its title, kind and status.
3. At `umbrella`, a member that has not opted in is skipped and named the way `find` names it; with no member opted in the call refuses with `umbrella_refusal`; a literal `all` with no umbrella declared reads every opted-in project of `workspace.toml`.
4. An entry anchor `<key>:<token>` packs its `cites`, `cited-by` and `mutual` neighbours, dedups by reference, excludes same-document citers from the exposure, and arms the tap until an evidence-carrying `reviewed` event says `held`.
5. A linked-worktree session packs its own checkout's documents with no main twin and no overlay.

---

### Task 1: `context` at `project` and `repo` reads the derived index

**Files:**
- Modify: `src/librarian/tools/context.rs` (`call`, `pack_entry_anchor`, new derived helpers in this file or a new `context_derived.rs` beside it)
- Modify: `src/librarian/derived/query.rs` (add `augmentation_shapes`)
- Modify: `src/prompts/guides/librarian.md` (only the `context` clauses this task makes false)
- Test: `src/librarian/tools/context_derived_tests.rs`

**Interfaces:**
- Consumes: `derived_checkout_for_read(ctx) -> Result<Option<&CurrentProject>>`, `find_derived::derived_page`, `find_semantic_derived::semantic_page`, `doc_ref::resolve_for_read`, `query::{documents_with_key, document_at, edges_from, edges_to, events_of}`, `extract::entry_sections`, `read_fresh`.
- Produces: `pub(crate) struct AugmentationShape { pub prompt: String, pub render_template: Option<String> }` and `pub(crate) fn augmentation_shapes(conn: &Connection) -> rusqlite::Result<HashMap<String, AugmentationShape>>` (key: `rel_path`); a derived pack function Task 2 calls per member, `async fn pack_derived(ctx, sources: &[PackSource], a: &Args, …) -> Result<Value>` where a `PackSource` is one checkout's git root, its documents in scope and its old ids. Name and split are the implementer's; Task 2 must be able to feed it several checkouts.

- [ ] **Step 1: Write the failing tests** in `context_derived_tests.rs` (opted-in fixtures as the file's `fx`/`opted_in` helpers build them):
  - `a_derived_context_reads_no_old_table_but_ids_and_live_fields`: drop every catalog table but `artifact` and `artifact_augmentation`, call with no topic and no anchor in a checkout holding one active goal tracker (`kind: tracker`, `tags: [goal]`, `status: active`); assert the call is `Ok`, `markdown` starts with `## Active goals`, and the tracker's title is in it.
  - `a_document_only_the_index_holds_is_packed`: a committed document with no old row, found by topic substring (no embedder); assert its title, `kind/status` and `rel_path` appear and its old id is in `included_ids`.
  - `a_file_grain_anchor_packs_its_derived_neighbours`: `a.md` cites `[[b]]`, `c.md` cites `[[a]]`; `anchor_id` = `a`'s key, then its hex id; assert both calls include `a`, `b`, `c` in that priority and that `b`'s body excerpt is present.
  - `an_entry_anchor_by_key_and_token_packs_cites_cited_by_and_mutual`: ledger `L` with `## F-1 — x` citing `[[M:F-2]]`, ledger `M` with `## F-2 — y` citing `[[L:F-1]]`, ledger `N` citing `[[L:F-1]]`; `anchor_id` = `<key of L>:F-1`; assert `M:F-2` is `mutual`, `N`'s entry is `cited-by`, each reference appears once, and the reference strings are `<key>:<token>`.
  - `the_tap_counts_distinct_citing_documents_and_disarms_on_held`: ATTESTATION_EXPOSURE_THRESHOLD distinct citing documents plus one same-document citer; assert armed (count excludes the same-document citer); append a `reviewed` event with `entry`, `instrument`, `observed`, `verdict: held` to the anchor's document; assert disarmed; with `verdict: refuted` or a missing `instrument`, still armed.
  - `an_augmented_document_shows_its_sidecar_prompt`: a tracker with a committed sidecar `prompt: STANDING`; assert `> Standing instruction: STANDING` and that it sorts before a plain document; with no old augmentation row the header says `last refreshed: never | refresh #0`.
  - `a_worktree_session_packs_its_own_checkout_only`: linked worktree with a document changed there; assert the worktree's title, one entry per document, no main twin.
- [ ] **Step 2: Run them, see them fail.** `scripts/with-slot.sh cargo test --lib -- context_derived_tests`. Expected: each new test fails (the old arm reads `artifact`, the entry anchor needs `slug`, the derived prompt is never read).
- [ ] **Step 3: Implement.** Choose the arm with `derived_checkout_for_read` as today; on `Some(project)` take the derived arm and never touch `gc`, the overlay, `existing_ids` or the old links. Discovery: a topic with an embedder and derived vectors → `semantic_page` (one chunk per document, 51, as now); a topic otherwise → `derived_page` with the old arm's title/topic `contains` `Or` plus the archived hide; no topic and no anchor → `derived_page` with the goal filter, limit 11; an anchor without `:` → `resolve_for_read(ctx, project, fresh, "anchor_id", text)` then `edges_from(rel)` and `edges_to(key)` (resolved `file` and `entry` edges, deduped by document), anchor first. Rows: `DocumentRow` by `rel_path`; read the file at `git_root.join(rel_path)` through the `ReadDoor`. Entry anchor `<key>:<token>`: `documents_with_key(key)` (exactly one, else fall through to the file-grain path as today's `None`), `entry_sections` of its text; outgoing = `edges_from(rel)` whose `line` lies in the entry's `heading_line..=end_line` and whose `kind` is `entry`; incoming = `edges_to(key)` with `token == Some(token)`, each attributed to the source document's entry section that holds its `line`; appraisals = `events_of(conn, rel, Some(&["reviewed"]), None, None, 200)` with the same evidence rule as `last_appraisal`. Header: `augmentation_shapes` for prompt and template; `refresh_count`, `last_refreshed_at` and `params` from `augmentation::get_batch` by old id when a row exists, else `0`, `never`, `{}`.
- [ ] **Step 4: Run the tests, see them pass,** plus every existing `context` test (`scripts/with-slot.sh cargo test --lib -- context`). Mutate once per new test (e.g. read the title from the old row, count a same-document citer, skip the `held` check), see red, restore.
- [ ] **Step 5: Commit** by pathspec: `feat(librarian): context reads the derived index at project and repo`.

### Task 2: `context` at `umbrella` and `all`, and one `derived_scope_for_read`

**Files:**
- Modify: `src/librarian/tools/mod.rs` (add `derived_scope_for_read`), `src/librarian/tools/scope.rs` (a literal `all` member set), `src/librarian/tools/context.rs`, `src/librarian/tools/find.rs` (841, 1017), `src/librarian/tools/refresh_stale.rs` (30)
- Test: `src/librarian/tools/context_derived_tests.rs`, `src/librarian/tools/scope.rs` tests

**Interfaces:**
- Consumes: Task 1's derived pack over several checkouts; `scope::derived_members`, `members_of`, `umbrella_refusal`, `mark_skipped_members`, `derived_page_scoped`, `semantic_page_scoped`.
- Produces: `pub(crate) enum DerivedScope<'a> { Checkout(&'a CurrentProject), Members(scope::Members), Absent }` and `pub(crate) fn derived_scope_for_read<'a>(ctx: &'a ToolContext, scope: Scope, policy: UmbrellaPolicy) -> Result<DerivedScope<'a>>`: `Checkout` is `derived_checkout_for_read`'s `Some` at `project`/`repo` (its refusals unchanged); `Members` at `umbrella`/`all` (refusing with `umbrella_refusal` when `checkouts` is empty); `Absent` when the context does not read derived. With `UmbrellaPolicy::Literal`, `all` maps every root of `ctx.workspace.roots` to a member (one checkout per git root, opt-in read as `members_of` reads it); with `Require`, `all` keeps today's umbrella meaning.

- [ ] **Step 1: Write the failing tests:**
  - `an_umbrella_context_packs_the_opted_in_members_and_names_the_others`: two opted-in members and one without the line; topic substring hits a document in each opted-in member; assert both titles are packed, and the skipped member is named exactly as `find` names it at the same scope (compare the two responses' skip fields).
  - `an_umbrella_context_with_no_member_opted_in_refuses`: assert the recoverable error equals `umbrella_refusal("umbrella", …)`'s text.
  - `a_literal_all_reads_every_opted_in_project_without_an_umbrella`: a workspace of two opted-in roots and no `[[umbrella]]`; `scope: "all"`; assert both are packed.
  - `goal_trackers_at_umbrella_come_from_every_member`: no topic, no anchor; one active goal tracker per member; assert both under `## Active goals`.
  - In `scope.rs` tests: `derived_scope_for_read` returns `Checkout` at `project`, `Members` at `umbrella`, `Absent` for an `Absent` context, and `find`'s `all` still refuses without an umbrella (Require) while `context`'s does not (Literal).
- [ ] **Step 2: Run them, see them fail.**
- [ ] **Step 3: Implement** `derived_scope_for_read` and the literal-`all` member set; route `context`, `find` (both checks) and `refresh_stale` through it with no behaviour change for `find` and `refresh_stale` (their existing tests stay green unchanged); feed Task 1's pack from `derived_page_scoped` / `semantic_page_scoped` at `umbrella`/`all`. An anchor at `umbrella`/`all` resolves in the session's own checkout, as at `project`; the scope widens discovery only.
- [ ] **Step 4: Run the tests, see them pass,** plus `scripts/with-slot.sh cargo test --lib -- context find refresh_stale scope`. Mutate once per new test, see red, restore.
- [ ] **Step 5: Commit** by pathspec: `feat(librarian): context reads member indexes at umbrella and all; one derived_scope_for_read`.

### Task 3: Integrate

- [ ] Whole-branch Opus review (reconnaissance; `buddy:architecture-snow-lion` for the new scope enum and the shared pack), one fix wave, a scoped re-review; then follow `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`* on the operator's word. After the merge: update the STATE paragraph of `.codescout/memories/artifact-identity-state.md` (E7e-3 done; the carried set) and write the E7e-4 plan with the operator.

## Non-goals

- The live augmentation fields (`refresh_count`, `last_refreshed_at`, `params`, and `params` rendered through `render_template`) stay on the old catalog: E7e-4 owns the refresh cycle that writes them.
- Old ids (`included_ids`, `old_id_for`, `old_ids`) stay: E8.
- Deleting the old arm of `context`, `shadowed_main_ids`, `overlay_exclusions` and the old-path tests: E7e-5.
- `context`'s `max_tokens`, ranking order, excerpt length and anchor reserve do not change.
