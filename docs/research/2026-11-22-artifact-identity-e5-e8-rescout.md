---
id: '42c34d3decd3e8d7'
kind: research
status: draft
title: 'E5 to E8 re-scout: the remaining identity plans measured against the box era'
---

# E5 to E8 re-scout: the remaining identity plans measured against the box era

Written 2026-11-22. Three read-only Sonnet scouts read the integration head `98bd24d4a` (worktree `.worktrees/e5e8-rescout-20261122`, detached) and `experiments` at `66f18e752` for the box side. The controller checked the load-bearing claims at the bytes (marked **checked**). Full reports: `docs/research/data/2026-11-22-e5e8-rescout-{e5,e6,e7e8}.txt`. The 2026-11-15 decomposition is in `docs/research/2026-11-15-artifact-identity-plan-e-scout.md`, sections E5 to E8.

## Where things stand

- `integration/identity-e4-e8-20261117` carries E1 to E4d. `experiments` has 29 commits past the merge base `fa6eae7db`. Its source changes touch `src/cli/boxes/`, `src/librarian/tools/doctor.rs` (+269 lines) and `update.rs`. They add no old-catalog reader or writer. They are pure functions (`closing_advisory` takes `abs_path`, plus `is_bug_record` and `box_key_of`). Expect textual conflicts in `doctor.rs` and `update.rs` at the next merge.
- Boxes on `experiments` (**checked**): 7 boxes with a readme, 4 ledgers (`albert-feedback`, `bugs`, `frictions`, `horizon`) and 3 streams (`context-migration`, `residuals`, `work-streams`). 83 flat files remain under `docs/trackers/*.md`, and 50 of them declare `entry_prefix` (**checked**).
- **Boxes never left the old catalog.** Box core verbs and box scripts write through the librarian door (`doc.create`, `doc.update`). On the integration head that door writes the file and the old-catalog row. Box core part 2 (`.worktrees/box-core-part-2-20261121`) uses `LibrarianDoor` with `create` and `update` (**checked**, `src/cli/boxes/write.rs:41`). Box reads (`list`, `show`, `find`) go through `load_collection_lenient` and use no catalog and no vectors.

## E5: search and reindex. Bigger than planned

Nothing of E5 has moved. E4a to E4d moved structured reads only.

- `reindex.rs` has no derived reference. It drives `indexer::index_repo_sync` and writes embedded marks to the old catalog. `status.rs` reads progress rows from the old catalog. `find` keeps `semantic` on the old catalog (`catalog::find::semantic_find`).
- The derived index has **no embedding layer**: no vector table, no embed queue, no embedded marker. Adding one means schema v3 to v4.
- **Chunk ids differ** (**checked**). Old: a random uuid (`catalog/chunk.rs:503`). Derived: `sha256(rel_path, chunk_ix, content_hash)` (`derived/build.rs:969`). No stored vector is addressable by a derived id. Every vector comes back by re-embedding or from the C3 cache.
- **The sqlite-vec vectors live in the old catalog** (**checked**: `SqliteVecArtifactStore` holds `Arc<Mutex<Catalog>>`, `artifact_store.rs:598`; table `artifact_vec_v2`). After E8 they have no home. The 2026-11-15 plan does not name one. The Qdrant collection name hashes the absolute path.
- The C3 cache exists (`vector_cache.rs`, keyed by `(model_key, input_hash)`), at the machine path E1 set. `reindex` already embeds through it. **Seeding is not built.** The fill level of the machine cache was not measured.
- `context` mode C (topic, semantic) and `status` are E5's (E4b-3 handoff, `docs/research/2026-11-19-artifact-identity-e4b3-context-scout.md`).
- E5's read side is independent. Its deletions are not: `refile` has one production caller, `mv.rs:517` (E7), and `delete.rs:218` calls the artifact-grain `store.delete` (E6).
- Gate risks still real: `tests/result_caps.rs` (`UPSERT_BATCH` has no cap-class line), `retired_vector_collection_present` (doctor, pinned in `doctor/derived_tests.rs`), embedding tests, 8+ `ArtifactVectorStore` implementations and doubles. New: the schema bump, E4d's test-module placement guard, the tool-surface byte budget.
- Size (scout's estimate, not measured): 8 to 12 files, about 800 to 1,500 production lines, 2,000 to 3,000 test lines.

## E6: the write flip. Still needed, and now the box-critical piece

- The door (`create`, `update`, `delete`) is what boxes write through. E6 must keep it resolving keys and writing files for every box verb. Box core part 2 depends on it.
- **Obsolete:** "update the derived index" as a write step. `derived/reader.rs:214` already refreshes from the working tree on read.
- **Smaller:** `update_entry`, `augment` and `doc(link)` each shrink to a small file-only change.
- **Still load-bearing, for the 50 flat trackers only:** `append_entry` and `entry_reservation`. No box script or box core verb calls `append_entry`. The reconnaissance skill still tells sessions to use it on session logs.
- **`event_create` is live:** 43 calls in 1 to 22 November on this machine (spec-drift verdicts, goal events, notes). No box uses it. What happens to its catalog-only rows on a document that is not single-writer is still open (scout question Q3).
- November usage from the audit log, this machine only: `append_entry` 11, `update_entry` 10, `augment` 15, `link` 5, `event_create` 43. The audit rows carry no artifact id, so the targets are unknown.
- Unchanged: the old indexer can stop only after E5 (`reindex.rs:484`, `librarian/mod.rs:830`). The `KeyUse::Write` guard moves too.
- E5 must still come first.

## E7: move, overlay, guard. Unchanged and not started

- `resolve_write_target` (`tools/worktree.rs:239`) has 8 non-test callers: `append_entry` (2), `link` (2), `augment`, `event_create`, `rekey_prefix`, `update`, `update_entry`. Box writes through `doc(update)` and `update_entry` pass through it.
- Shadow rows, `worktree_registration`, `merge_worktree.rs` (1,879 lines), `reseat_worktree`, the `append_entry` refusal, the doctor worktree checks and the indexer refusal (`indexer.rs:401`) all exist.
- `mv.rs` (3,426 lines), `doc(graft)`, `fix=rehome`, `fix=prune_missing` exist. `cutover/rename.rs` (875) and `cutover/rewrite.rs` (1,910) are used only by `cutover/plan.rs`. `tracker_migration/` has its own `rewrite.rs`.
- Guard: three signals (augmented oracle, stamped frontmatter id, ledger `entry_prefix`). `librarian_sync.rs` has one caller (`edit_markdown.rs:1703`).
- The "box write verbs refuse a linked worktree" rule exists only in specs. No such refusal is in code on either tree.

## E8: the deletion tail. Larger, and the cutover is no longer dead

- Sizes now (integration head): `catalog/` 30,482 lines (25,854 without `audit/`; the 2026-11-15 figure was 24,719 and its basis was not reproduced), `gc.rs` 1,331, `migrate_v6.rs` 907, `ids.rs` 46, `derived/diff.rs` 2,477, `derived/old_catalog.rs` 394, `audit_log.rs` 876, `cutover/` 12,447, `cli/cutover.rs` 2,402, `tests/cli_cutover.rs` 604.
- **The cutover has live users** (**checked**). `cli/trackers.rs` imports `load_and_plan`, `CommonArgs`, `CodeRefs` and the plan's `Class`/`Status` (lines 23, 27, 28). Precondition (a) of `trackers apply` runs a cutover plan. `tracker_migration/inventory.rs`, the trackers tests and the `migrating-trackers` skill depend on it too. Deleting the cutover breaks `trackers apply|inventory|check` while 83 flat trackers remain. `code_refs.rs` needs a new home, not deletion.
- `scope_of`/`Scope` has a third importer, `tools/doc_ref.rs:27`.

## Proposed new sequence (controller's proposal, for the operator)

1. **Merge `experiments` into integration first.** It is small now (29 commits), and the known conflicts are `doctor.rs` and `update.rs`.
2. **E5a: a derived embedding layer.** Schema v4 marker, a vector store keyed by derived chunk id, `reindex` runs the derived refresh then embeds derived chunks through the C3 cache. `doc(find, semantic)`, `status` and `context` mode C read it. It needs the decision on where vectors live (question 1).
3. **E5b: cache seeding.** It fills the C3 cache from the old vectors before the cutover, so ship day does not re-embed the corpus. It can merge into E5a if small.
4. **E6a: the door** (`create`, `update`, `delete`, `link`, `augment`): file-only, keys over the derived index. This is the piece boxes depend on.
5. **E6b: the rest** (`append_entry` allocator, `event_create`, the catalog-only doctor checks, the indexer stop). Its size depends on question 3.
6. **E7** as planned, with `refile` deleted here, not in E5. Can split into E7a (move) and E7b (overlay and guard).
7. **E8a: the catalog tail** (`catalog/`, audit, `gc`, `migrate_v6`, `derive-shadow`, `diff.rs`, `old_catalog.rs`).
8. **E8b: the cutover**, only after the tracker migration ends, with `code_refs.rs` and the plan's `Class`/`Status` moved into `tracker_migration/` first.

## Questions for the operator

1. **Where do vectors live after the old catalog?** (a) a vector table in each checkout's `derived.db`, refilled from the machine-level C3 cache, so a second checkout costs cache hits, not embeddings; (b) one machine-level store beside the cache, keyed by content. Controller's pick: (a). It keeps one derived file per checkout, which E1 settled, and the cache already removes the cost of a second copy.
2. **Does the cutover stay until the tracker migration ends** (E8 split into E8a and E8b)? Controller's pick: yes, because `trackers apply` needs it today.
3. **The 50 flat trackers with `entry_prefix`:** migrate them to boxes before E6b, so the `append_entry` allocator can go; or flip `append_entry` to files as planned. Controller's pick: decide after one count of which flat trackers still get entries (the audit rows do not name targets; `git log` per file can).
4. **`event_create` on a shared document** (scout question Q3 of 2026-11-15) is still open, and it now has 43 live calls a month.
5. Still open from E4d: P19, P20, P33, and bug I4 (`doctor(scope="repo")` has no total time bound).

## Not verified

- The fill level of the machine C3 cache.
- Embed-title parity between the old path and derived `document.title`.
- Whether `derived::refresh::update` can be called from `reindex` as it is.
- Qdrant payload read-back of the key.
- Which trackers the November `append_entry` and `event_create` calls hit.
- Which doctor checks are catalog-only.
- Whether `trackers apply` ran for the frictions migration, and how many of the 83 flat files are migration candidates.

## Decisions

- **2026-11-22, question 1, operator: (a).** After the old catalog, the vectors live in a vector table in each checkout's `derived.db`, refilled from the machine-level C3 cache. E5a builds that table; no machine-level vector store is added.

- **2026-11-22, question 1 revised, operator: B.** Measured: this checkout has 53,105 derived chunks and searches through Qdrant (server-build default, `CODESCOUT_QDRANT_URL` set). A sqlite-vec full scan at that size (0.1.9, 768 dims) took p50 79.5 ms at k=200 and 165.4 ms at k=1000, linear in size. So: a sqlite-vec user gets the vector table in `derived.db`; a Qdrant user gets a Qdrant collection keyed by derived chunk id. Measuring Qdrant again, and maybe dropping it, is the horizon experiment [[2026-11-22-measure-the-qdrant-vector-path-against-sqlite-vec-and-decide]].
