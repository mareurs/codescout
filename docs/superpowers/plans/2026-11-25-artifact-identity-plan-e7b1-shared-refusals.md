# Artifact identity Plan E7b-1: a fact with no text home is refused, not kept as a row — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `event_create` and `doc(link)` never record a fact as an old catalog row alone: an event or a link on a shared document, and every other row-only skip of the derived arm, is refused before any write, with a one-line pointer to where the fact belongs.

**Architecture:** One predicate, `event_text::shared_document_refusal`, is split out of `twin_home_refusal` and read by both arms of both verbs and by the cutover's link export. On the derived arm, the twin checks that today give a skip reason (`twin`, `plan_line`, `target_form`, `mutates_forms`) become refusals and move before the first write (`ensure_rows`, the destination's status write). The old arm gets only the shared-document refusal; its contained `single_writer` skip and the O2 skip stay.

**Tech Stack:** Rust 2021, the derived index (`src/librarian/derived/`), the librarian tools (`src/librarian/tools/`).

**Spec:** `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (§ E7b-1; its decisions (ii) and approach 3, and the controller's calls it marks). Parent: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ The store boundary, § Writes). Decisions: D11 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md`; E7a's O1 and O2 (`docs/superpowers/plans/2026-11-24-artifact-identity-plan-e7a-cutover-to-d12.md`).

**Base:** `experiments` at `caaf64f52`. Work in a worktree `.worktrees/e7b1-shared-refusals-20261125` on branch `feat/e7b1-shared-refusals-20261125`.

**Where this sits.** E7b-1 is code only and depends on no migration. E7b-2 (params ledgers into boxes, the params refusal, the guard) follows; E7c removes the old arms.

## Global Constraints

- No refusal, answer or report line names an absolute path (the tools' and the cutover's existing rule).
- Every new agent-facing string is English and states the current situation only (`src/prompts/README.md`). A guide change under `src/prompts/guides/` runs `… cargo test --lib prompts` and keeps the guide repo-neutral: it names no codescout box key.
- A refusal is a `LibrarianRecoverableError`, returned before any write: no ensured row, no worktree fork, no file byte changed, no event, edge or observation row.
- The text formats of `## Events` and `## Relations` do not change. `twin_home_refusal` keeps its signature, its texts and its O1 rule.
- Unchanged skips: `kind has no text twin`; the O2 reason `TWIN_READ_BY_PROGRAM` (both arms); a link's `already present` (the line exists, so the fact has text). The derived arm refuses every other row-only skip. The old arm gets only the shared-document refusal; its other row-only skips stay until E7c removes it: `target not nameable` (an `also_mutates` target and a link destination), `rel is not a label`, `document unreadable`, `source file is not in this worktree` (a source with no worktree copy cannot be judged), and its contained `single_writer` condition (`not a single-writer document`, no `single_writer: true`).
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>` (written `… <filter>` below); `cargo clippy --all-targets -- -D warnings` before each commit; the full `./scripts/gate.sh --check` once, at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached` first; never `--no-verify`; never `git add -f`. Trailer: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Never write to the machine-wide catalog from a test.

## Rulings

- **R1 — One shared-document predicate.** `pub(crate) fn shared_document_refusal(doc: &str) -> Option<&'static str>` in `src/librarian/catalog/event_text.rs` holds the body of `twin_home_refusal` after its kind check (frontmatter does not parse; a ledger; a collection index; same texts, same order). `twin_home_refusal(doc, kind)` becomes `twin_kind_refusal(kind).or_else(|| shared_document_refusal(doc))`. No second rule is written anywhere.
- **R2 — The refusal text.** `pub(crate) fn refusal_on_shared(verb: &str, shown: &str, reason: &str) -> String` in `event_text.rs` gives one line of three parts: what (`<verb>: <shown> is not written`), why (`reason`, verbatim), where instead. Where instead, by reason: a ledger → `record it in an entry document of its own (in a box: codescout box <key> add)`; a collection index → `record it in the entry it is about`; frontmatter does not parse → `fix the frontmatter of <shown> first`. `shown` is the backticked `rel_path` (derived arm) or `document_label` (old arm). The exact wording of the where-instead clauses is the implementer's; the three parts are not.
- **R3 — Derived `event_create`: every row-only skip refuses, before step 2.** After the write guard is taken and before `ensure_rows`, a new `fn preflight_twin(ctx, target, a, forms) -> Result<()>` runs, for a kind with a twin only: the O2 check (a skip: `preflight_twin` returns `Ok` and `twin` skips later, as today); the read of the document (an unreadable document refuses, its text the `document unreadable: …` reason with `without_path`); `shared_document_refusal` (refuses, R2); a `forms` `Err` (an `also_mutates` target with no `[[key]]` form refuses with its `target not nameable: …` reason). `twin` keeps its checks as a second line of defence; after `preflight_twin` they cannot fire except by a race, and then they still skip.
- **R4 — Old `event_create`: the shared document refuses.** In the old arm's `call`, when `single_writer_target` returns the reason of `shared_document_refusal` (a ledger, a collection index, frontmatter does not parse), the call refuses with R2 before its rows are written, naming the document by `document_label`. Every other `Err` of `single_writer_target` stays a skip.
- **R5 — Derived `doc(link)`: every row-only skip refuses, before step 2.** In `link_derived::call`, step 1 refuses: the source is shared (read through the write door as `splice_line` does; `shared_document_refusal` on its text; R2 with verb `doc(link)`); `label_for_rel` fails (`rel is not a label: …`); `form` is an `Err` (`target not nameable: …`). They run before the read-only source plan and before a superseding destination's status write. `already present` stays a skip. Only the source is judged: a link *to* a ledger is allowed.
- **R6 — Old `doc(link)`: the shared source refuses.** In `link::call`'s old arm, the source document's text is read and `shared_document_refusal` refuses (R2) before `plan_relation_line`'s other checks and before any write. Its other skips (`rel is not a label`, `target not nameable`) stay skips.
- **R7 — The cutover's link export follows R5's source rule.** `export_links` reads `shared_document_refusal(text)` first; when `Some`, every link of the document is `unrecoverable` with the reason `no committed home: <reason>` (the prefix the events export uses, `docs/manual/src/concepts/artifact-cutover.md:258-260`), and the text is unchanged. The other link classes are unchanged.

## Review Focus

1. A `status_change` (or `superseded_by`) event on a ledger: not refused; it writes the frontmatter field as today (a kind with no twin is outside R3/R4). Pinned in Task 1.
2. A ledger that code also reads (O2, e.g. a ledger under a dot directory): skipped with the O2 reason, not refused (O2 runs first). Pinned in Task 1.
3. A refusal in a linked worktree, for a document the main checkout has a row for: no fork row, no file change (the refusal precedes `ensure_old_row`). Pinned in Tasks 1 and 2.
4. A superseding link whose source is a ledger: refused, and the destination's `status` is unchanged on disk. Pinned in Task 2.
5. A link from a ledger whose identical relation line is already present: refused (the shared check runs first), not `already present`. Pinned in Task 2.

---

### Task 1: An event with no text home is refused

**Files:**
- Modify: `src/librarian/catalog/event_text.rs` (`shared_document_refusal`, `refusal_on_shared`, `twin_home_refusal`; tests near `:567`)
- Modify: `src/librarian/tools/event_create_derived.rs` (`call` between the write guard and `ensure_rows`, new `preflight_twin`, module doc steps 1 and 4 at `:9-26`, the `twin` doc comment at `:327-329`)
- Modify: `src/librarian/tools/event_create.rs` (old arm `call` at the `single_writer_target` use; its doc comment at `:418-423`)
- Modify: `src/prompts/guides/librarian.md:214`, `docs/manual/src/concepts/artifact-cli.md:92-121` (which reasons skip, which refuse)
- Test: `event_text.rs` tests, `src/librarian/tools/event_create_derived_tests.rs`, the old arm's tests in `event_create.rs`

**Interfaces:**
- Produces: `pub(crate) fn shared_document_refusal(doc: &str) -> Option<&'static str>`; `pub(crate) fn refusal_on_shared(verb: &str, shown: &str, reason: &str) -> String`. Task 2 and Task 3 use both.

- [ ] **Step 1: Write the failing tests.**
  - `event_text.rs`: `shared_document_refusal_gives_the_three_reasons_of_twin_home_refusal` (for a ledger, a collection index and unparseable frontmatter, `shared_document_refusal(d) == twin_home_refusal(d, "note")`; for a box entry and a plain document both are `None`); `refusal_on_shared_names_the_document_the_reason_and_where_instead` (each of the three reasons: the line contains `shown`, the reason verbatim, and its where-instead clause; no `/home` or leading `/`).
  - `event_create_derived_tests.rs`: `a_note_on_a_ledger_is_refused_and_writes_nothing` (file bytes equal, no event row, no `artifact` row inserted for the ledger, the error names `rel_path` and `a ledger`); same for `a_note_on_a_collection_index_is_refused_and_writes_nothing`; `a_note_whose_also_mutates_target_has_no_key_is_refused`; `a_note_on_an_unreadable_document_is_refused`; Review Focus 1 `a_status_change_on_a_ledger_still_writes_its_field`; Review Focus 2 `a_note_on_a_ledger_that_code_reads_is_skipped_not_refused` (`text_twin` starts `skipped: ` + `TWIN_READ_BY_PROGRAM`, the row is written); Review Focus 3 `a_refused_note_in_a_linked_worktree_forks_nothing`.
  - Old arm (`event_create.rs` tests, gate closed): `the_old_arm_refuses_a_note_on_a_ledger`; `the_old_arm_still_skips_a_document_without_the_flag` (unchanged answer `skipped: not a single-writer document`).
  - Rewrite the existing tests that assert `skipped: not a single-writer document: a ledger` / `…: a collection index` / `target not nameable` on `event_create` (found by `grep` in `event_create.rs` and `event_create_derived_tests.rs`) into refusal tests; keep each test's fixture.
- [ ] **Step 2: Run.** `… event_text`, `… event_create` — the new tests fail.
- [ ] **Step 3: Implement R1-R4.** Doc comments name this plan's R-numbers; the module doc of `event_create_derived.rs` says which checks refuse and which skip.
- [ ] **Step 4: Run** `… event_text`, `… event_create`, `… prompts`, `… cutover::` (the events export reads `twin_home_refusal`; it must not change); clippy.
- [ ] **Step 5: Commit** `feat(events): an event with no text home is refused, not kept as a row (E7b-1 R1-R4)`.

### Task 2: A link with no text home is refused

**Files:**
- Modify: `src/librarian/tools/link_derived.rs` (`call` step 1; module doc `:1-27`; `plan_line` doc)
- Modify: `src/librarian/tools/link.rs` (old arm `call` before `plan_relation_line`; `plan_relation_line` doc `:44-54`)
- Modify: `src/prompts/guides/librarian.md:239`, `docs/manual/src/concepts/artifact-cli.md` (the `doc link` / `artifact link` paragraph: which reasons refuse)
- Test: `src/librarian/tools/link_derived_tests.rs`, `link.rs` tests (`link_write_tests.rs` if the old arm's tests live there)

**Interfaces:**
- Consumes: `shared_document_refusal`, `refusal_on_shared` (Task 1).

- [ ] **Step 1: Write the failing tests.**
  - `link_derived_tests.rs`: `a_link_from_a_ledger_is_refused_and_writes_nothing` (source bytes equal, no edge row, no ensured row); `a_link_from_a_collection_index_is_refused`; `a_link_to_a_ledger_is_written` (destination shared, source a plain document: the line is written); `a_link_whose_destination_has_no_key_is_refused` (no edge row); `a_link_whose_rel_is_not_a_label_is_refused`; Review Focus 3 `a_refused_link_in_a_linked_worktree_forks_nothing`; Review Focus 4 `a_superseding_link_from_a_ledger_leaves_the_destination_status`; Review Focus 5 `a_link_from_a_ledger_with_the_line_present_is_refused`.
  - Old arm (gate closed): `the_old_arm_refuses_a_link_from_a_ledger`; `the_old_arm_still_skips_a_target_it_cannot_name`.
  - Rewrite the existing derived-arm tests that assert `skipped: target not nameable` or `skipped: rel is not a label` (`grep` in `link_derived_tests.rs`) into refusal tests.
- [ ] **Step 2: Run.** `… link` — the new tests fail.
- [ ] **Step 3: Implement R5 and R6.**
- [ ] **Step 4: Run** `… link`, `… prompts`; clippy.
- [ ] **Step 5: Commit** `feat(link): a link with no text home is refused, not kept as an edge row (E7b-1 R5-R6)`.

### Task 3: The cutover reports a link from a shared document; the parent spec states the rule

**Files:**
- Modify: `src/librarian/cutover/links.rs` (`export_links`; its doc `:15-25`; tests)
- Modify: `docs/manual/src/concepts/artifact-cutover.md:258-260` (the link half of `no committed home`)
- Modify: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` — the store-boundary row for `note`, `verdict`, … and observations ("on a shared document … an entry document of its own") and the § Writes line for `event_create` and `doc(link)`: state the refusal, with a dated amendment note naming `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (the parent spec already carries amendments in this form, "amended 2026-11-17").
- Test: `links.rs` tests, `src/librarian/cutover/plan.rs` tests, `tests/cli_cutover.rs` if it pins a link from a ledger

**Interfaces:**
- Consumes: `shared_document_refusal` (Task 1).

- [ ] **Step 1: Write the failing tests.** `links.rs`: `a_link_from_a_ledger_is_unrecoverable_and_leaves_the_text` (reason `no committed home: not a single-writer document: a ledger`, text unchanged); `a_link_from_a_collection_index_is_unrecoverable`. `a_link_on_an_unflagged_document_is_exported` stays green. `plan.rs`: `the_plan_of_the_committed_export_writes_nothing` for a fixture with a link from a ledger and a link from a plain document (fixed point: the second plan moves 0).
- [ ] **Step 2: Run.** `… cutover::` — the new tests fail.
- [ ] **Step 3: Implement R7**, then the manual and the parent spec text.
- [ ] **Step 4: Run** `… cutover::`, `… cli::trackers`, and `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --test cli_cutover`; clippy.
- [ ] **Step 5: Commit** `feat(cutover): a link from a shared document has no committed home (E7b-1 R7)`.

## Self-review (controller, 2026-11-25)

- Spec coverage (§ E7b-1 of the design): shared events (T1), shared links (T2), every other derived-arm row-only skip (T1: unreadable, frontmatter, `also_mutates` form; T2: label, destination form), source-only judging (T2), the cutover rule (T3), docs and the parent-spec amendment (T1-T3). The guard is E7b-2 step 4, not here, as the design orders.
- The named exceptions are the design's: O2 and the old arm's contained condition; plus `kind has no text twin` and `already present`, which keep a text home or need none.
- Types: `shared_document_refusal` and `refusal_on_shared` are defined in T1 and only consumed after.
