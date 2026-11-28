# Artifact identity plan E7e-2: a hex id outside the checkout refuses

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In a Checkout context, `get`, `graph`, `state_at` and `event_list` never serve a document from an old-catalog row: a hex id that the derived index does not hold refuses, and the dead worktree overlay hint of `get` goes. After this plan the only old-catalog reads left in a derived `get` are the ones the rest of the series owns (listed in Non-goals).

**Architecture:** `read_by_hex` (`src/librarian/tools/doc_ref.rs`, `fn read_by_hex`) returns `ReadResolution::OldCatalog { id }` in two places: a row whose path lies under neither root, and a file of the checkout that the index keeps in `skipped`. Both become refusals with the texts `HEX_NOT_HELD_WHERE_INSTEAD` and `HEX_FILE_NOT_INDEXED_WHERE_INSTEAD`, which already exist; `HEX_NOT_HELD_WHERE_INSTEAD` names `workspace=<the checkout that holds it>`, an MCP argument the CLI refuses (`src/cli/call.rs:381`), so it also carries `CLI_PROJECT_REMEDY` as every other refusal does (`mod.rs`, `no_project_refusal`). The variant `ReadResolution::OldCatalog` then has no producer and goes, with its two consumers that already refuse or bail (`append_entry_derived.rs`, `write_target.rs`). `Read::OldCatalog` (`derived_read.rs`) and `Subject::OldCatalog` (`get_derived.rs`) stay for `DerivedSource::Absent` contexts only. The overlay hint (`get.rs`, "Overlay hint" block) is deleted; `shadow_main_pairs` stays, because `find`'s old arm still calls it until E7e-5.

**Tech Stack:** Rust (`src/librarian/tools/`), the tests of `doc_ref.rs`, `derived_read.rs`, `get_derived_tests.rs`.

**Spec:** `docs/superpowers/plans/2026-11-27-artifact-identity-plan-e7e1-reads-never-fall-back-to-the-old-catalog.md` (E7e-1) and the series state in `.codescout/memories/artifact-identity-state.md` ("Still reading the old catalog in production": hex-id `get`/`graph`/`state_at`/`event_list` for a row outside the checkout is the E7e-2 item).

## Global Constraints

- **Operator decision (binding, 2026-11-28):** no old-catalog fall back for a read in a Checkout context. A hex id the index does not hold refuses.
- **IRON LAW** (`CLAUDE.md`): one model, one text per situation. Reuse `HEX_NOT_HELD_WHERE_INSTEAD` and `HEX_FILE_NOT_INDEXED_WHERE_INSTEAD`; add no new refusal text. No refusal names an absolute path.
- `DerivedSource::Absent` contexts keep every old arm. A test moves to `Absent` only if its subject is the old arm; the report lists each with what it pinned.
- No write changes. `write_target.rs` and `append_entry_derived.rs` lose only the arm for a variant that no longer exists.
- Agent-facing text states the current situation only. A guide clause you cannot prove from a test is deleted, not reworded; `librarian.md` stays within its 2500-byte section cap.
- Subagents pass `workspace=<worktree>` on every codescout call. Commit by pathspec with the trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`; never commit `Cargo.lock`.

## Measured inputs (2026-11-28, `experiments` at `aaed448be`; re-measure at the bytes)

- `read_by_hex` returns `OldCatalog` at the "outside both roots" branch and at `is_skipped`. The four verbs that consume it: `get` (`get_derived::subject`, `get.rs:370`), `graph.rs:52`, `state_at.rs:220`, `timeline.rs:47` (`event_list`). `append_entry_derived.rs:165` refuses the variant; `write_target.rs:203` bails on it.
- Tests that pin the old behaviour: `derived_read.rs` `a_hex_id_follows_resolve_for_read_not_the_old_resolver` (around lines 622-640), `doc_ref.rs` tests around lines 2907 and 2966, and `get_derived_tests.rs:430` (`old_catalog_facts_still_come_by_the_old_id`; its subject is the facts read by a Checkout subject's old id, which stay).
- No production code inserts a `worktree_of` link (`LINEAGE_REL` is written only by test seeds: `worktree.rs:315`, `context.rs:2599`, a test at `worktree.rs:492`). The write tests assert none after E7d (`create_derived_tests.rs:236`, `update_derived_tests.rs:185`, `old_row.rs:889`). `find.rs` takes no overlay on the derived path (E4a-R9).
- `include_observations` has no caller outside `src/cli/doc.rs`, the schema and tests; `claude-plugins` has none.
- Left in a derived `get` after this plan, with owners: the `augmentation` block, `provenance` and `freshness` inputs read from the old catalog (E7e-4: `commit_refresh` writes them, `list_stale` and `refresh_stale` read them); `observations` (the old `note` writer is `event_create.rs:554`; goes with a decision on that writer); the `entry_filter` params fallback (14 dormant ledgers, E8).
- Not measured: how many production sessions pass a hex id outside the checkout.
- `HEX_NOT_HELD_WHERE_INSTEAD` (`doc_ref.rs`) is a `const &str` that says `workspace=<the checkout that holds it>` and no CLI remedy; tests pin it at `derived_read.rs:~640`, `doc_ref.rs:~2397` and `~2450` (a literal copy), `link_dir_tests.rs:~76`. `CLI_PROJECT_REMEDY` is a `const &str` too, so the text cannot be a `concat!`; it becomes a function.

## Review Focus

1. `get`, `graph`, `state_at` and `event_list` with a hex id of a row under neither root refuse with `HEX_NOT_HELD_WHERE_INSTEAD`, and read no old-catalog table other than the one lookup of the row's path (the guard table drops the other catalog tables).
2. A hex id of a skipped file of the checkout (symlink, non-UTF-8, outside the key space) refuses with `HEX_FILE_NOT_INDEXED_WHERE_INSTEAD`; a key for the same file refuses as before.
3. A key and a hex id of a document the index holds still resolve, in a main checkout and in a linked-worktree session (the session-path id of `ensure_old_row`).
4. An `Absent` context still serves the old row for the same ids.
5. `get` of a document in a worktree session no longer carries `overlay_hint`, and no test or guide still names it.
6. The not-held refusal says what a CLI caller can do (`--project <root>`) as well as `workspace=`, once, in one line; the not-indexed refusal is unchanged.

---

### Task 1: a hex id outside the checkout refuses; the overlay hint goes

**Files:**
- Modify: `src/librarian/tools/doc_ref.rs` (`read_by_hex`; delete the `ReadResolution::OldCatalog` variant and its doc; `HEX_NOT_HELD_WHERE_INSTEAD` becomes `fn hex_not_held_where_instead() -> String` that appends `CLI_PROJECT_REMEDY`, and every caller and test that pinned the constant calls it), `derived_read.rs`, `get_derived.rs` (their `match` arms and doc comments), `append_entry_derived.rs`, `write_target.rs` (the dead arm), `get.rs` (delete the "Overlay hint" block).
- Modify: the tests listed in Measured inputs; `read_gate_tests.rs` gains the hex-id legs.
- Modify: `src/prompts/guides/*.md` only where a clause says a hex id is served from the old catalog or names `overlay_hint` (grep first).

**Interfaces:**
- Produces: `ReadResolution` has one variant, `Checkout(ReadTarget)`; `resolve_for_read` returns `Err(LibrarianRecoverableError)` for every id the index does not hold. `with_subject` returns `Read::OldCatalog(id)` only when `derived_checkout_for_read` is `Ok(None)` (Absent); `get_derived::subject` returns `Subject::OldCatalog(id)` only in the same case.

- [ ] **Step 1: Write the failing tests.** In `read_gate_tests.rs`: `a_hex_id_of_a_row_under_neither_root_refuses_for_get_graph_state_at_and_event_list` (refusal contains the `HEX_NOT_HELD_WHERE_INSTEAD` text, no absolute path, and with every catalog table but `artifact` dropped the call still refuses, so no further old read runs); `a_hex_id_of_a_skipped_file_refuses_with_the_not_indexed_text`; `a_get_in_a_worktree_session_has_no_overlay_hint`; `the_not_held_refusal_names_the_cli_remedy_once` (contains `workspace=` and `--project`, one line, no absolute path). In `derived_read.rs` and `doc_ref.rs`, change the tests that pinned `OldCatalog` to pin the refusals. `an_absent_context_still_serves_a_hex_id_from_the_old_row` stays green. FAIL first (show RED).
- [ ] **Step 2: Implement.** `read_by_hex` returns the two refusals; delete `ReadResolution::OldCatalog` and fix every `match`; delete the overlay hint block of `get.rs` and any import it alone used. Prove each new test bites with one mutation (return `OldCatalog`-equivalent for the outside row; re-add the hint) and restore afterwards.
- [ ] **Step 3: Text.** Grep the guides and `docs/manual` for "overlay_hint" and for a hex id served from the old catalog; delete or correct only what a test proves. Re-run the guide pin tests.
- [ ] **Step 4: Run** `cargo test --lib -- doc_ref derived_read get_derived get_ graph state_at timeline read_gate write_guard prompts`, `cargo test --no-fail-fast --tests`, `./bundled/fmt-mine.sh --check`, clippy `-D warnings` with default features and `--no-default-features`. Expected: no failure except one the report shows comes from `experiments` (name it). **Commit** by pathspec.

### Task 2: integrate

- [ ] Whole-branch Opus review (reconnaissance; `buddy:architecture-snow-lion` for the variant removal), one fix wave, a scoped re-review; then follow `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`* on the operator's word. After the merge: update the STATE paragraph of `.codescout/memories/artifact-identity-state.md` (E7e-2 done; the carried set as measured above) and write the E7e-3 plan with the operator.

## Non-goals

- The `augmentation` block, `provenance` and `freshness` inputs of a derived `get` (E7e-4, with `refresh`/`gather`, `list_stale`).
- `observations` and the `note` writer at `event_create.rs:554`; the `entry_filter` params fallback (E8).
- Deleting `shadow_main_pairs`, `Read::OldCatalog`, `Subject::OldCatalog` and the old arms (E7e-5).
