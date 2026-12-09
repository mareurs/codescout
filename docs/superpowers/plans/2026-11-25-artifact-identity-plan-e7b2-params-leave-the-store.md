# Artifact identity Plan E7b-2: the params ledgers leave the store Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the two live params ledgers into boxes, then refuse every params write, then cut the markdown guard down to its one signal, a declared `entry_prefix`.

**Architecture:** Tasks 1 and 2 are data moves done in the main checkout with the operator, each behind an approval table. Tasks 3 and 4 are code, built in a worktree by subagents, and merge only after Tasks 1 and 2 are committed (a params ledger must leave the store before its writes are refused). Params stay readable in the old catalog until E8 deletes it.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/util/librarian_guard.rs`), Python one-shot migration scripts, `codescout box`.

**Spec:** `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (§ E7b-2). Parent: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Decisions: D11, D12 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md`; operator decision B (2026-11-25): params ledgers end, they migrate into boxes.

## Status (2026-11-25)

- **Tasks 1 and 2 are done**, in the main checkout, on `experiments`: Task 1 `df3e268d7` (the 37 entries `036f21921`..`53c07d344`, script `6b92b74ee`, live pointers `4750a3e02`); Task 2 `b69998317` (the 53 entries, script and mapping `cdcd5283f`, live pointers `09ade4a61`). Their evidence: `docs/research/data/2026-11-25-e7b2-*`.
- **The boxes moved after the tasks ran.** Box collections landed in `experiments` (`b871a93d5`): `docs/trackers/ledgers/windows/` is now `docs/boxes/quality/windows/` (key `quality-windows`), `prompt-hamsa` is `docs/boxes/codescout/prompt-hamsa/` (key `quality-prompt-hamsa`), `context-migration` is `docs/boxes/runtime/context-migration/`. The short keys still resolve. The two migration scripts name the old folder, so they are evidence and no longer run as they are.
- **Tasks 3 to 5 are open.** Wherever their text says `docs/trackers/ledgers/<key>/`, read `docs/boxes/<box>/<key>/`.

## Global Constraints

- No backward compatibility (D11). A refusal replaces a silent write.
- A refusal is a `LibrarianRecoverableError`, returned before any write: no file byte, no catalog row, no event, edge or observation row changes. No refusal names an absolute path.
- Refusal text, one line, three parts (what, why, where instead): `<doc> keeps its entries in augmentation params, which codescout no longer writes; move the ledger into a box with codescout trackers (the migrating-trackers skill), and record new entries in a box (codescout box <key> add)`. The words are the builder's; the three parts are not.
- `doc(augment)` without `params`, `params_path` or `entry_collection` (prompt, `params_schema`, `render_template`) is unchanged.
- Agent-facing text is English and states the current situation only. `get_guide` guides stay repo-neutral: no codescout box key in `src/prompts/guides/`. A guide change runs `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`.
- Never write the machine-wide catalog (`~/.local/share/librarian/catalog.db`) from a test or a script. Scripts open it with `?mode=ro`.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`; `cargo clippy --all-targets -- -D warnings` before each commit; the full `./scripts/gate.sh --check` once at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached` first; never `--no-verify`, never `git add -f`. Trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Nothing is pushed without the operator's word.
- Every codescout call of an implementer passes `workspace="<abs path of its worktree>"`. A call without it writes into the main checkout.
- The release that carries Task 3 waits for the claude-plugins bugs entry `2026-11-25-prompt-hamsa-records-its-audits-as-augmentation-params-which` to close (D10). Merging Task 3 into `experiments` does not.

## Measured inputs (2026-11-25, read-only)

| | `windows-platform-support` | `prompt-hamsa-audit-log` |
|---|---|---|
| Catalog id | `52451519052d207c` | `59ebeebb6ed05c89` |
| Params rows (`artifact_augmentation.params`) | 37 in `issues` | 50 in `audits` |
| Headings in the file | 37 (`WIN-1..37`; 38 is the high-water mark) | 53 ([[2026-11-25-a-48-session-opener-how-to-decide-block-measure-before:A-48]], [[2026-11-25-a-54-system-prompt-md-two-main-session-only-bullets-removed:A-54]], [[2026-11-25-a-56-onboarding-prompt-and-iron-law-3-guide-cut-candidates:A-56]] have none in params) |
| Row fields | `id, area, status, summary, ref, since` | `id, date, artifact, gap, move, prediction, confidence, outcome` |
| Status values | fixed 25, mitigated 8, open 3, deferred 1 | `outcome` is free text; 8 rows empty |
| `entry_prefix` | none | `A` |
| Sidecar holds params | no | no |
| Box | `windows`, template `issues` | `prompt-hamsa`, template `buddy/skills/prompt-hamsa/box` (claude-plugins) |

Params writers (grep of `params` and `entry_collection` over the write tools): `append_entry` (`append_entry.rs`, `a.entry_collection`), `update_entry`, `doc(augment)` (`augment.rs`), **`doc(update)` with `patch.params` (`update.rs:45`, `:706`, `:877`, `:931`) and `doc(create)` with `augment.params` or `augment.entry_collection` (`create.rs:51`, `:55`, `finalize_in_tx` at `:550`)**. The spec's step 3 lists three of the five; the plan refuses all five. Recon entry: `2026-11-25-e7b-2-the-params-refusal-list-misses-doc-update-with-patch`.

## Rulings

- **R1.** A refusal names the document by the `id` argument the caller passed (the key it knows), not by `rel_path`: the tool has not resolved a path before the refusal, and resolving one needs the catalog the refusal must not touch. Cost if wrong: the refusal shows a key, not a path.
- **R2.** `windows` entries take kind `bug` (the only kind of the `issues` template). The old token stays in the title (`WIN-7: <summary>`) so a grep for a citation still finds the entry. The one `deferred` row takes `open`, its reason kept in the body. Cost if wrong: one status to change by hand.
- **R3.** After Task 4 a document that declares `expects_augmentation` or carries a hex `id:` but declares no `entry_prefix` is directly editable (spec step 4). The 14 dormant sidecars that declare `entry_collection` become hand-editable until E8 migrates them. Cost if wrong: an edit of an Index table that the old catalog does not follow; the params are already dead for writes.
- **R4.** Tasks 1 and 2 do not use `trackers apply`: its inventory sees repeated tokens in nested headings and no dry run exists, and the rows live only in the old catalog (`context-migration` entries of 2026-11-25). They use a read-only script and a body-compare, as claude-plugins did.
- **R5 (operator, 2026-11-25).** `legibility_scan` and `audit_doc_refs` write their state as params through `create::call` and `augment::call` (Task 3 found it; bug `2026-11-25-legibility-scan-and-audit-doc-refs-keep-their-state-as-augmentation`). They get the refusal like any other writer: no bypass. Their success tests are deleted and one test per feature pins the refusal; their code, CLI and manual stay. Cost if wrong: two experimental features produce nothing until E8 gives them a box or removes them. Task 3 also owns Step 6 (dead code) in full and the stale hints that still tell an agent to `augment` with `entry_collection` (`old_row.rs` `refuse_without_augmentation` and any other agent-facing text found by grep).
- **R6.** On the old arm the door resolves the typed key to a hex id before the writer runs, so the old-arm refusal names that hex id; the derived arm names the key as typed. Both are the `id` the writer received. Accepted: the old arm goes in E7c.

## Review Focus

1. A params call that names no `entry_collection` and no `params` on `doc(augment)` still works (prompt-only augment). Pinned in Task 3.
2. `params_path` pointing at a file that does not exist refuses with the params refusal, not an I/O error: the refusal comes first. Pinned in Task 3.
3. A linked-worktree session gets the refusal and forks nothing (no shadow row, no `worktree_fork` event). Pinned in Task 3.
4. A second run of a migration script writes nothing and says so. Pinned in Tasks 1 and 2.
5. A document with `expects_augmentation` and no `entry_prefix` is writable after Task 4; a document with `entry_prefix` stays refused for frontmatter writes. Pinned in Task 4.

---

### Task 1: `windows-platform-support` moves into the box `windows`

Main checkout, with the operator. No subagent.

**Files:**
- Create: box `docs/boxes/quality/windows/` (made by `codescout box new`), 37 entries
- Create: `docs/research/data/2026-11-25-e7b2-windows-to-box.py` (the script, kept as evidence)
- Move: `docs/trackers/windows-platform-support.md` to `docs/research/2026-11-25-windows-platform-support-notes.md`, cut to its static sections (scope, rules); remove `docs/augmentations/docs-trackers-windows-platform-support.yaml`
- Modify: every file that cites the old path (dry run first)

**Interfaces:**
- Produces: box key `windows`; entries titled `WIN-<n>: <summary>`; the new notes path for the repoint.

- [ ] **Step 1: Make the box.** `codescout box new issues windows --title "Windows platform support"`. Read `codescout box windows`; the statuses are `open`, `fixed`, `mitigated` and the others of the `issues` template.
- [ ] **Step 2: Write the script** with two modes. `table` prints one line per row: id, `status` of the row, the status the box gets (R2), first 60 characters of `summary`. `apply` reads the 37 rows from the catalog with `sqlite3.connect("file:<catalog>?mode=ro", uri=True)` and runs `codescout box windows add` once per row, the body made of the row fields (`area`, `since`, `ref` as bold lines) and the text of its `## WIN-<n>` section; it skips a row whose title a live entry holds and says so.
- [ ] **Step 3: Run `table`; show it to the operator.** Wait for the approval. Expected: 25 fixed, 8 mitigated, 4 open (3 and the `deferred` one).
- [ ] **Step 4: Run `apply`.** Expected: 37 entries. Run it again: expected `0 written, 37 present`.
- [ ] **Step 5: Verify.** A body-compare in the script: for each of the 37 rows every field value appears in the entry body, and the section text is byte-identical. Expected: `37 of 37`. Commit the box and the script by pathspec.
- [ ] **Step 6: Move the file.** `git mv` the tracker to the notes path, cut the 37 record sections and the Index table out of it, remove the sidecar. Dry-run `codescout box repoint '<json>'` and `scripts/repoint_files.py` for the citations (inventory: 58 path mentions, 27 of them in frozen files, which stay), then run them. Commit.
- [ ] **Step 7: File what surprised you** in `codescout box context-migration add` (one fact per entry) and commit those files by name.

### Task 2: `prompt-hamsa-audit-log` moves into the box `prompt-hamsa`

Main checkout, with the operator. No subagent.

**Files:**
- Create: box `docs/boxes/codescout/prompt-hamsa/` from the folder `/home/marius/work/claude/claude-plugins/buddy/skills/prompt-hamsa/box` (`codescout box new <folder> prompt-hamsa`), 53 entries
- Create: `docs/research/data/2026-11-25-e7b2-hamsa-to-box.py`
- Move: `docs/trackers/prompt-hamsa-audit-log.md` to `docs/research/2026-11-25-prompt-hamsa-audit-history.md`, cut to the History and Protocol (P-1..P-8) sections; remove its sidecar
- Modify: the citations of the old path (dry run first)

**Interfaces:**
- Consumes: the template statuses `open`, `held`, `partial`, `failed`, `unobserved`; kind `audit`.
- Produces: box key `prompt-hamsa`; the new path of the Protocol, which claude-plugins' `references/eval.md` and `docs/templates/eval-pre-registration.md` must cite (bugs entry item 4 and `context-migration` entry `prompt-hamsa move`).

- [ ] **Step 1: Make the box** from the template folder. Read `codescout box prompt-hamsa`.
- [ ] **Step 2: Write the script**, as in Task 1 Step 2, with `table` printing per audit: id, first 80 characters of `outcome`, proposed status. Proposed status: `open` for an empty outcome; otherwise the verdict word at the start of the outcome (`held`, `refuted` as `failed`, `NOT SUPPORTED` as `failed`, `does not ship` as `failed`, a measured partial result as `partial`); any outcome the script cannot place prints `?`. The three audits with a heading and no row ([[2026-11-25-a-48-session-opener-how-to-decide-block-measure-before:A-48]], [[2026-11-25-a-54-system-prompt-md-two-main-session-only-bullets-removed:A-54]], [[2026-11-25-a-56-onboarding-prompt-and-iron-law-3-guide-cut-candidates:A-56]]) take their fields from the section text and status `open`.
- [ ] **Step 3: Run `table`; show it to the operator.** Every `?` and every `failed` or `partial` line gets the operator's reading. Wait for the approval; write the approved statuses into a mapping file the script reads.
- [ ] **Step 4: Run `apply`**, then again. Expected: 53 entries, then `0 written, 53 present`. The entry body holds the row fields verbatim and, for entries that have a record section, that section verbatim.
- [ ] **Step 5: Verify** with the body-compare. Expected: `53 of 53`. Commit the box and the script.
- [ ] **Step 6: Move the file** as in Task 1 Step 6. Run `codescout box repoint` in dry-run first.
- [ ] **Step 7: Tell claude-plugins** the new Protocol path through a notice (`post_notice` to its session, or its bugs entry item 4). File surprises in `context-migration`; commit by name.

### Task 3: every params write is refused

Worktree `.worktrees/e7b2-params-refusal-20261125`, branch `feat/e7b2-params-refusal-20261125`, from `experiments` after Tasks 1 and 2.

**Files:**
- Create: `src/librarian/tools/params_refusal.rs`
- Modify: `src/librarian/tools/append_entry.rs` (`call`), `update_entry.rs` (`call`, `call_derived`), `augment.rs` (`call`), `update.rs` (`call`, `catalog_only_fields`), `create.rs` (`call`, `AugmentSpec`), `src/librarian/tools/mod.rs`
- Test: `src/librarian/tools/params_refusal_tests.rs`; the existing tests of the five writers
- Docs: `docs/manual/src/concepts/artifact-cli.md`, `src/prompts/guides/librarian.md`, spec step 3 (five writers), parent spec § Writes

**Interfaces:**
- Produces: `pub(super) fn params_write_refusal(doc: &str) -> LibrarianRecoverableError` in `params_refusal.rs` (R1: `doc` is the caller's `id`). Each writer tests its own fields; no shared predicate exists.

- [ ] **Step 1: Write the failing tests** in `params_refusal_tests.rs`, one per writer, each on a seeded params ledger: the call returns the refusal, the ledger file bytes are unchanged, the catalog row (`artifact_augmentation`, `artifact_observation`, `events`) is unchanged. Names: `append_entry_with_params_is_refused_and_writes_nothing`, `update_entry_is_refused_and_writes_nothing`, `augment_with_params_is_refused_and_writes_nothing`, `augment_with_entry_collection_is_refused`, `update_with_patch_params_is_refused_and_writes_nothing`, `create_with_augment_params_is_refused_and_writes_nothing`. Review Focus 1 to 3: `augment_with_a_prompt_only_still_works`, `augment_with_params_path_to_a_missing_file_gets_the_refusal_not_an_io_error`, `a_linked_worktree_params_write_is_refused_and_forks_nothing`.
- [ ] **Step 2: Run them to see them fail.** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib params_refusal`. Expected: the refusal tests FAIL.
- [ ] **Step 3: Implement `params_write_refusal`** and call it first in each writer, above the arm branch, so both arms refuse: `append_entry::call` when `a.entry_collection.is_some()`; `update_entry::call` always; `augment::call` when `params`, `params_path` or `entry_collection` is set (before `params_path` is read); `update::call` when `patch.params.is_some()`; `create::call` when `augment.params` or `augment.entry_collection` is set.
- [ ] **Step 4: Run the new tests.** Expected: PASS.
- [ ] **Step 5: Fix the tests that wrote params through the five tools.** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian`. A test whose subject is the removed write is deleted. A test whose subject is a read, a render, the doctor or the cutover seeds its params through `catalog::augmentation::upsert` (a library call, not a tool) and keeps its assertions. List each deleted test with its reason in the report file.
- [ ] **Step 6: Remove dead code.** Use `references` on each library function the five writers alone called (`augmentation::append_entry`, `update_entry`, `refuse_entry_patch`, `merge_params` and the helpers they leave). A function with no non-test caller goes with its tests.
- [ ] **Step 7: Docs.** The guide and manual say params ledgers move to boxes and new records go to a box. Amend spec step 3 to name five writers. Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`. Bump `ONBOARDING_VERSION` only if `src/prompts/README.md` says the change needs it.
- [ ] **Step 8: Commit** by pathspec: `feat(librarian): every params write is refused (E7b-2)`.

### Task 4: the guard keeps one signal

Same worktree, after Task 3.

**Files:**
- Modify: `src/util/librarian_guard.rs` (`guard_not_librarian_managed`, `guard_with_oracle`, the oracle slot and its install functions), `src/librarian/adapter.rs` (`CatalogAugmentationOracle`, `install_augmentation_guard_oracle`), `src/librarian/mod.rs`, `src/server.rs:454`, `tests/server_installs_librarian_hooks.rs`
- Test: `src/util/librarian_guard.rs` tests

**Interfaces:**
- Consumes: `declared_entry_prefixes(text: &str) -> Vec<String>` (unchanged).
- Produces: `guard_not_librarian_managed(path, text, abs_path, access)` refuses only when the text declares an `entry_prefix`; `AugmentedArtifactOracle`, `install_augmented_oracle` and `install_augmentation_guard_oracle` no longer exist; `is_librarian_artifact` stays only if `references` shows a caller outside the guard.

- [ ] **Step 1: Write the failing tests.** `a_document_with_expects_augmentation_and_no_entry_prefix_is_writable`, `a_document_with_a_hex_id_and_no_entry_prefix_is_writable`, `a_document_with_an_entry_prefix_stays_refused_for_frontmatter_writes` (Review Focus 5). Expected before the change: the first two FAIL.
- [ ] **Step 2: Implement.** Remove the augmented and stamped signals and the oracle with its install and the call at `server.rs:454`. Delete the guard tests that pin those two signals (`an_augmented_artifact_is_guarded_even_with_no_frontmatter_id`, the `a_stamped_*` and `the_stamped_*` tests, `installing_an_oracle_replaces_the_one_before_it`) and the oracle test of `tests/server_installs_librarian_hooks.rs`. Keep every `entry_prefix` test.
- [ ] **Step 3: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian_guard` and `… cargo test --test server_installs_librarian_hooks`. Expected: PASS.
- [ ] **Step 4: Update the refusal texts** of the guard that name the stamped route, if any remain; run the `prompts` test filter.
- [ ] **Step 5: Commit**: `refactor(guard): the guard keeps a declared entry_prefix only (E7b-2)`.

### Task 5: integration

Controller, main checkout.

- [ ] **Step 1:** whole-branch review on Opus (reviewer loads `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion`), one fix wave, one scoped re-review.
- [ ] **Step 2:** `./scripts/gate.sh --check` in the background; expected green.
- [ ] **Step 3:** merge into `experiments` by fast-forward after merging `experiments` into the branch; update the `STATE` line of `.codescout/memories/artifact-identity-state.md`; nothing is pushed.
