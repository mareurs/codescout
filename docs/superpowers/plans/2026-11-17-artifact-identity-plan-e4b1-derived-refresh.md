---
id: '3d15ddaff72748a7'
kind: plan
status: draft
title: 'Artifact identity Plan E4b-1: a derived-index refresh proportional to the change'
owners:
- marius
tags:
- identity
- plan-e
- e4b
- derived-refresh
topic: artifact-identity
---

# Artifact identity Plan E4b-1: a derived-index refresh proportional to the change — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the refresh of `<git root>/.codescout/derived.db` cost what the change costs: a read after one commit or one edit under 300 ms, a new worktree seeded from the main checkout, and a cold build under 8 s, with every result equal to a full build.

**Architecture:** A refresh first plans: it compares the stored checkout (commit, an inputs digest, the stored working-tree layer) with the new state and gets either "full" (with a reason) or a set of changed paths. A proportional refresh rereads only those paths, rewrites only their rows, and re-resolves the few rows that depend on the key index (owner keys, edges of six kinds, index problems) against an index built from stored tokens. The history walk diffs its first-parent commits in parallel batches and folds them in order. A linked worktree with no index copies the main checkout's index before its first refresh.

**Tech Stack:** Rust, rusqlite (bundled SQLite: `VACUUM INTO`, `BEGIN IMMEDIATE`), git2 (one `Repository` per worker thread), `std::thread::scope`; the `librarian::derived` modules of E2, E3 and E4a.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ G1 "One store"; § The catalog is derived: "A rebuild from scratch is always correct; incremental indexing by content hash is an optimisation whose result must equal a rebuild (a test asserts it)"; § Tests: "a rebuild equals the incremental index"). Inputs: E4a state `a680b3800e040a32` (§ Measurements, § Known limits: "E4b gates"), Plan E scout `02d716631c64e393` (§ E4).

## Where E4b-1 sits

The operator split E4b on 2026-11-17: **E4b-1** (this plan) is the refresh work that the E4a state doc names as the gate before any other repository or reader is flipped. **E4b-2** is the event and history readers (`event_list`, `state_at`, `timeline`, `workspace_state_at`, `context`, `graph`) and `doc(find)` at `scope=repo|umbrella|all`. Then E4c, E4d, E5 to E8 as in the E4a state doc.

## What the scout measured (2026-11-17, release, 64 cores, `/dev/shm` clone of this repository at `4fea971a1`, 2877 `.md` files, 8237 first-parent commits)

Phase timers were added to `rebuild_from` in a scratch worktree and never committed.

| Path | Total | Where the time goes |
|---|---|---|
| (a) first `open_fresh` | 19.2 s | history walk 16.3 s, parse 0.9 s, write 1.46 s, scan 0.33 s |
| (b) second open (current) | 43 ms | |
| (c) after one commit | 2.04 s | write 1.27 s, scan 0.32 s, cache reads 0.26 s, key index 0.12 s, history `Extended { commits: 1 }` 25 ms |
| (d) after one working-tree edit | 2.03 s | write 1.21 s, scan 0.31 s, cache reads 0.30 s, key index 0.13 s |
| (e) linked worktree seeded by copying the index, same `HEAD` | 1.86 s | as (d); history `Reused`, 0 parsed |
| (f) linked worktree, no seed, at `HEAD~1` | 19.1 s | history walk 16.4 s |
| (g) linked worktree seeded, at `HEAD~1` | 18.1 s | history walk 16.2 s (the seed's history is at a descendant) |

Rows in the index: `chunk` 48,461 (40.5 MB of text), `edge` 4,952 of which 61 have a kind that depends on the key index, `document` 2,680, `entry` 2,271, `doc_history` 13,671, `problem` 43. The write cost is the delete and reinsert of every chunk; the scan reads every blob; the cold cost is the walk. (c) and (d) miss E4a's 2 s line on this run.

## Rulings made while writing this plan

Each ruling names what it costs if it is wrong. The executor records further rulings in the SDD ledger. Rulings R3, R4, R6, R7, R8, R10, R12 and R13 and the new R16 to R18 were amended on 2026-11-17 after the Opus plan review (`plan-review.md` in the SDD workspace: C1, C2, I1 to I8, M1 to M11).

- **E4b1-R1 Scope** (operator, 2026-11-17): as in "Where E4b-1 sits".
- **E4b1-R2 Branch.** Worktree `.worktrees/e4b1-refresh-20261117`, branch `feat/e4b1-refresh-20261117` from `integration/identity-e4-e8-20261117` (`4fea971a1`). It lands there by `git merge --ff-only`; nothing reaches `experiments` before the cutover window (Q4). Every code commit subject ends with `(E4b-1)` or `(E4b-1 Task N)`.
- **E4b1-R3 Equality is the contract.** Every refresh path (full, proportional, seeded) leaves an index whose `dump_all` equals that of a fresh index refreshed once to the same commit and working tree. An assertion that compares two dumps of indexes (`assert_eq!(dump_all(a), dump_all(b))` and its relatives) in the existing tests of `incremental.rs`, `worktree.rs`, `reader.rs` and `history.rs` is never edited; a task that needs to edit one to pass has a defect, not a fix. A test that pins a shape the task changes on purpose follows it, and each such edit is listed in the task's report: Task 2 (the schema: `the_dump_leaves_out_the_clone_identity_columns`, `the_checkout_row_is_the_only_place_a_path_appears`, the version-1 emptying test's expected `user_version`, the `refuse_older` text), Task 4 (the `Refresh::Updated` struct literal in `a_new_commit_is_seen_and_extends_the_history`), Task 5 (Task 4's test that names `FullReason::IndexChanged` is deleted with the variant). Cost: none; it is the spec.
- **E4b1-R4 Parallel walk.** `walk_from` collects the first-parent commits in batches of `WALK_BATCH = 256`, diffs each batch's commit pairs on `min(available_parallelism, WALK_THREADS_MAX = 8)` scoped threads (each opens its own `git2::Repository` at `repo.path()`), and folds the results in walk order with the current sequential logic. A position the fold never reaches (the tracked set emptied, `stop` met, or an earlier position was absent) has no effect, whatever its diff gave, errors included. The parallel phases only record: a parent that cannot be read, a diff error and a `status_at` error are kept as a per-position (per-delta) `Result` and surface only when the fold reaches that position (that delta as a hit of a tracked path), exactly where the sequential walk returns them. `threads = min(threads, pairs in the batch)`; a batch of one pair, or `threads = 1`, runs on the calling thread with no spawn and no second `Repository`. Rows, `tracked` and `bounded` equal the sequential walk's. Cost: a cold build keeps up to 8 cores busy for about 2 s.
- **E4b1-R5 Schema v3.** `checkout` gains `inputs_digest TEXT NOT NULL` as its LAST column (a reader selects `checkout` by position); `problem` gains `origin TEXT` (the document's `rel_path` for a problem one document decides, NULL for a key-index problem); `history_meta` holds at most one row (`one INTEGER PRIMARY KEY CHECK (one = 1)`). A file at `user_version` 2 whose tables are exactly version 2's is emptied and rebuilt, as a version-1 file is today. Cost: every existing `derived.db` (development copies only: E4a-R22, no release) pays one cold build.
- **E4b1-R6 Inputs digest.** `BuildInput::inputs_digest(&self, parser_version: &str) -> anyhow::Result<String>` is the SHA-256 (lowercase hex) of, each followed by a NUL byte: `SCHEMA_VERSION`, the given `parser_version` (the `Parser`'s own: `Parser::PRODUCTION.version` is `PARSER_VERSION`, and a test parser has its own), `incremental::rules_hash(&rules)`, `present:<text>` or `absent` for the commit's `.codescout/key-space.toml`, the repo name, and its name source. `rebuild_from` stores the digest computed with the parser it is given. A proportional refresh runs only when the stored digest equals the new one. The `PARSER_VERSION` doc paragraph gains one sentence: a stored value changed without a bump now survives every proportional refresh, until the next full build. Cost if the digest misses an input: rows built under the old input survive.
- **E4b1-R7 The change set.** Paths to reread = every `.md` path on either side of the tree diff from the stored commit to the new one (git2's own tree diff read as path bytes, never `crate::git::diff_trees`, which rewrites `\` to `/`; no rename detection, every path of the tree, case-sensitive extension) ∪ every path of the stored `worktree_layer` ∪ every path of the new layer ∪ the documents whose stored `augmentation.sidecar_rel_path`, or whose `sidecar_missing` / `sidecar_invalid` problem row (`origin` = the document), names a path of that diff or a directory that a diff path lies under (a diff path that starts with `<sidecar>/`), or a path that is an ancestor of the sidecar path (a directory on the way replaced by a link). A document marked only by its sidecar is also checked for an unspellable name. `plan` opens its own read transaction, so Task 4 calls it OUTSIDE its write transaction. "Full" when: there is no `checkout` row (`NoCheckout`); the digest differs (`InputsChanged`); the stored commit or its tree cannot be read, or the diff fails on an absent object (`CommitUnreadable`); a diff path (either side) or a path of either layer is not valid UTF-8 or contains `\` or U+FFFD (`UnspellablePath`: `scan_commit` spells such names lossily, so one spelling can name two files, and a reread by spelling would drop or keep rows wrongly). Cost: those exotic names pay a full rebuild; a missed dependency leaves a stale row, and the randomized test of Task 5 is the net.
- **E4b1-R8 The base is checked again under the write lock.** The proportional write opens `BEGIN IMMEDIATE`, reads the `checkout` commit and digest and the `worktree_layer` rows again, and when they differ from what the plan read, rolls back and runs the full path (`BaseMoved`). When they equal the NEW target, another refresh already wrote what this call would write: commit nothing and report `Incremental { reread: 0 }`. Cost: two servers refreshing toward different states may both pay a full rebuild.
- **E4b1-R9 Rows that depend on the key index** (Task 5): `document.owner_key` of every document, `edge.kind` and `edge.dst_key` of every stored edge whose kind is `file`, `entry`, `unknown_key`, `key_collision`, `undefined_token` or `ambiguous_token`, and the `problem` rows with `origin` NULL. They are recomputed against a `KeyIndex` built from the stored `(rel_path, entry tokens)` of the unchanged documents plus the reread ones; only rows that differ are written. A stored edge's `Reference` is rebuilt from `target_repo`, `target_key`, `target_token` (`edge_target`'s inverse). Until Task 5, Task 4 runs the full path (`IndexChanged`) whenever a reread path changes the index input (a document added, removed, skipped or unskipped, or a changed set of entry tokens). Cost: none after Task 5.
- **E4b1-R10 Seeding.** In `open_fresh`, after the guard and before `schema::open`, only when: the repository is a linked worktree (`repo.is_worktree()`); none of `guard::CATALOG_NAMES` exists in the worktree's `.codescout` (`TargetExists` otherwise: a stale `-wal` or `-shm` beside a deleted `derived.db` would be replayed onto a seed and corrupt it); and the main working tree (`Repository::open(repo.commondir())`, whose canonical commondir equals this repository's; a bare repository has no working tree: `NoSource`) holds a regular-file index (`symlink_metadata`). The source is opened ONLY read-only (`Connection::open_with_flags(src, SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX)` with a busy timeout), never with `schema::open` (which would empty an older-schema index of the main checkout) and never read-write (which checkpoints and deletes the other checkout's WAL); its `user_version` must equal `SCHEMA_VERSION` (`SourceUnusable` otherwise). The copy goes into a fresh temporary file `.codescout/derived.db.seed-<pid>-<nanos>` (covered by the ignore line `/.codescout/derived.db*`), in one read transaction of the source: by `VACUUM INTO`, unless Task 6 step 1 measures the copy over 150 ms for an index of this repository's size, in which case by the online backup API (`rusqlite` feature `backup`; no new crate), and the choice is ledgered. (Amended after Task 6: the 150 ms line only selects the mechanism, it is not a budget. Measured on this repository's index, `VACUUM INTO` took 203-234 ms, so the backup API (about 176-193 ms on `/dev/shm`) was chosen. The real budget is the seed plus the first refresh: about 250-272 ms on `/dev/shm` and about 480 ms on a disk-backed checkout, against a cold build of about 5.5 s.) The temporary file is `sync_all`ed, hard-linked to `derived.db` (this fails when the target appeared meanwhile, so a seed never replaces an index), and the temporary name removed. Any seeding failure is logged at `info` and the refresh builds as without a seed. Cost: a broken seed costs one cold build; for microseconds the target has two links, and a concurrent opener's guard refuses with its recoverable "more than one hard link" text, which is misleading for that instant: accepted (a derived file, and the retry succeeds).
- **E4b1-R11 A refused working-tree file is a skip.** A read-door refusal of one working-tree file is a skip with reason `read_refused` (its layer row has its state and no hash), not a failure of every read. Any other I/O error still fails the read. Cost: while refused, the file's committed text is not indexed either.
- **E4b1-R12 Thresholds** (Task 8; release, a `/dev/shm` clone of this repository): (a) under 8 s, (b) under 100 ms, (c) under 300 ms, (d) under 300 ms, (e) the refresh after the seed under 300 ms, with the seed copy timed and reported beside it, (f) under 8 s, (g) under 8 s. A miss stops the plan: record the numbers, report, do not tune silently. The first suspect for (c) and (d) is `history::write`'s delete and reinsert of every `doc_history` row on each `Extended` (13,671 rows here), which this plan does not make proportional.
- **E4b1-R13 Shared entry.** `incremental::update` and `worktree::update_with_working_tree` both go through `refresh::refresh`; `build_full` never plans and always reports `Full(Build)`. The history step (`reusable`, `extend`, `walk`) runs before `BEGIN IMMEDIATE`, as in `rebuild_from`; only `history::settle(&tx, repo, commit, walked.as_ref())` runs inside the lock (`extend` opens its own transaction, and a walk inside the lock would hold it past the 5 s busy timeout). On `BaseMoved` the proportional path rolls back and calls the full path, which does its own history and discards the walk already made.
- **E4b1-R14 Deferred to E4b-2** (from the E4a whole-branch triage, untouched here): `report.history` can say `Reused` after `settle` dropped the history; an unknown stored `change_kind` walks with no log line; `read_stored` reads every row before the first-parent check; an extension reads H's tree twice; a shallow clone stays `Current` after `--deepen`; `is_current` vs `history::reusable` on a bounded index; no reader test for a bare repository.
- **E4b1-R15** No tool description, schema text or prompt surface changes. `TOOL_SURFACE_CHAR_BUDGET` stays 57_574.
- **E4b1-R16 Counts.** `BuildReport` counts stay table totals ("what one build stored", as its doc says): a proportional refresh counts the rows of each table after its write (six `SELECT count(*)` in the write transaction), so `unchanged_files_are_not_reparsed` stays green. `RefreshWork::Incremental { reread }` carries what was reread.
- **E4b1-R17 Test seams** are produced by the tasks that need them: `refresh_between(conn, input, parser, layer, changes, between_plan_and_write: &dyn Fn())` (Task 4; `refresh` calls it with a no-op), `seed_from_main_with(repo, root, catalog_of, between_copy_and_link: &dyn Fn()) -> Seeded` (Task 6; the seed receives the catalog path as a function value `catalog_of: fn(&Path) -> PathBuf` from `reader.rs`, so the tripwire allowlist needs no entry), and `#[cfg(test)] fn open_fresh_with(git_root: &Path, seeding: bool)` (Task 6; `open_fresh` and `open_fresh_with(.., true)` share one body; production has no such parameter).
- **E4b1-R18 The parse cache.** A proportional refresh does not use `incremental::sync_cache` (it deletes every row that is not in the list it is given): a new per-path function deletes the cache rows `WHERE rel_path IN (reread)` and inserts the rows the call parsed.

## Global Constraints

- Spec: "A rebuild from scratch is always correct; incremental indexing by content hash is an optimisation whose result must equal a rebuild (a test asserts it)." (E4b1-R3)
- Q4 / E4b1-R2: lands on `integration/identity-e4-e8-20261117` only; commit subjects end with `(E4b-1)` or `(E4b-1 Task N)`.
- `PARSER_VERSION` is bumped on any change to a stored derived value (`build.rs` doc paragraph). This plan changes no parse product, so it does not bump it; the schema bump (E4b1-R5) empties older files.
- Nothing reads `doc_history.status` or `doc_history.author` as the record (spec amendment `b6770f764`).
- No production file outside `src/cli/cutover.rs`, `src/librarian/derived/{schema,guard,reader}.rs` and `src/librarian/tools/testfixture.rs` names `derived_catalog_in` or `DERIVED_CATALOG_REL` (tripwire `only_the_reader_and_the_cutover_use_the_checkouts_catalog_path`). Seeding lives in `reader.rs`'s call path and takes the two paths as arguments, or the tripwire allowlist gains its file with a doc line (Task 6 decides, ledgered).
- Every cap-shaped constant (a name with `MAX`, `CAP`, `LIMIT` or `BUDGET`) carries a `// cap-class:` line (`tests/result_caps.rs`); `WALK_THREADS_MAX` is `// cap-class: NOT_A_CAP — a thread count; no result is bounded by it`.
- Refusals are recoverable errors that name no absolute path (E4a-R20); blocking work stays on `spawn_blocking` with no catalog lock.
- Tests build real git repositories (`derived::testkit`); no mock of git or of the index.
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on an untouched tree. Targeted runs: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test …`.

## Review Focus

1. **Two servers refresh one checkout at once**, so a plan is stale when its write starts. Expect both calls to succeed and the index to dump equal to one refresh. Tests: Task 4 `a_plan_made_before_another_refresh_falls_back_to_full` and `a_refresh_whose_target_another_writer_already_wrote_commits_nothing`; E4a's `two_readers_refreshing_at_once_both_succeed` stays green.
2. **`HEAD` moves by a reset, a rebase or an amend**, so the stored commit is no ancestor; or the stored commit was garbage-collected. Expect a proportional refresh in the first case (a tree diff needs no ancestry) and `Full(CommitUnreadable)` in the second, both dump-equal. Tests: Task 4 `a_reset_to_an_unrelated_commit_refreshes_proportionally_and_equal`; Task 3 `a_stored_commit_that_is_gone_plans_full`.
3. **A sidecar edited alone**, with no `.md` change, or a declared sidecar path that becomes a directory; and **a file name that is not UTF-8, holds `\` or U+FFFD**. Expect the document's `augmentation` row (or its `sidecar_missing` / `sidecar_invalid` problem) to follow, and an unspellable path to plan a full rebuild. Tests: Task 3 `an_edited_sidecar_alone_marks_its_document`, `an_unspellable_path_plans_full`; Task 4 `an_edited_sidecar_alone_refreshes_equal`.
4. **A change in one document that changes others' rows:** a new document defines a key others cite, a second document takes a key, a folder index appears, an entry token is appended (every `append_entry`). Expect the other documents' edges and owner keys to follow. Tests: Task 5 `index_changes_reach_unchanged_documents` (four cases) and `random_edit_sequences_refresh_equal_to_a_fresh_index`.
5. **Seeding while the main checkout's server writes its index**, or while another opener creates the worktree's index, or beside a stale `-wal`. Expect a consistent copy, the source untouched, and never a replaced index. Tests: Task 6 `a_seed_taken_during_an_open_write_transaction_is_consistent`, `seeding_never_replaces_an_index_that_appeared_meanwhile` and `no_seed_over_a_stale_wal`.

## File structure

| File | Change | Responsibility |
|---|---|---|
| `src/librarian/derived/history.rs` | modify | `walk_from` in parallel batches; `Workers` |
| `src/librarian/derived/schema.rs` | modify | schema v3; v2 emptied and rebuilt |
| `src/librarian/derived/build.rs` | modify | `inputs_digest`, `problem.origin`, `RefreshWork`, `FullReason`, `PARSER_VERSION` sentence |
| `src/librarian/derived/scan.rs` | modify | `scan_paths`; `Skip::ReadRefused` |
| `src/librarian/identity/index.rs` | modify | `KeyIndex::from_tokens`; `build` delegates to it |
| `src/librarian/derived/changes.rs` | create | the refresh plan: `Base`, `RefreshPlan`, `plan` |
| `src/librarian/derived/refresh.rs` | create | `refresh`: plan, then the proportional write or the full path |
| `src/librarian/derived/incremental.rs`, `worktree.rs` | modify | `update_with` and `update_with_working_tree` call `refresh::refresh`; `read_present` skips a refusal |
| `src/librarian/derived/seed.rs` | create | `seed_from_main`: copy the main checkout's index into a new linked worktree |
| `src/librarian/derived/reader.rs` | modify | calls the seed before the open; `Refresh::Updated` carries `work`; the measurement |
| `src/librarian/derived/mod.rs` | modify | declares `changes`, `refresh` |

## Before Task 1 (controller)

- [ ] `git worktree add .worktrees/e4b1-refresh-20261117 -b feat/e4b1-refresh-20261117 integration/identity-e4-e8-20261117`
- [ ] Post a session-bridge notice: E4b-1 started on that branch; integration still `4fea971a1`; Q4 unchanged.

---

### Task 1: The history walk diffs in parallel batches

**Files:** Modify `src/librarian/derived/history.rs` (`walk_from` and its tests).

**Interfaces:**
- Produces: `struct Workers { threads: usize, batch: usize }` with `Workers::production()` = `{ threads: min(available_parallelism, WALK_THREADS_MAX), batch: WALK_BATCH }`; `fn walk_from_with(repo, commit, stop, workers: Workers) -> anyhow::Result<Segment>`; `walk_from(repo, commit, stop)` calls it with `Workers::production()`. `walk`, `extend` and their signatures do not change.

- [ ] **Step 1: Failing tests** in `history.rs` tests:
  - `parallel_and_sequential_walks_give_equal_rows`: a generated chain of 40 commits (adds, edits, deletes, a rename, a re-add of a deleted path, one commit touching no `.md`); for `Workers { threads: 1, batch: 1 }`, `{ 4, 3 }`, `{ 8, 256 }`, `assert_eq!` on `rows`, `tracked` and `bounded`, also for `stop` = the 10th commit.
  - Fixture of the two absent-object tests: a chain of 6 commits numbered from the ROOT (c1 root … c6 tip), every document created by c3, every commit with a DISTINCT root tree (each adds a distinct file, so a deleted loose object belongs to one commit only); the objects deleted are loose files under `.git/objects`. The walk reads trees c6..c2 (c2 is c3's parent tree) and never reads c1's tree; `walk_from` errors (not `bounded`) when the TIP's tree is absent.
  - `an_absent_object_past_the_point_the_walk_stops_does_not_bound_it`: delete c1's tree; batch 6 (the parallel phase also diffs the pair (empty, c1) beyond the stop): `bounded == false`, rows equal `{ 1, 1 }`'s.
  - `an_absent_object_the_walk_reaches_bounds_it_at_that_position`: delete c4's tree (read at positions 2 and 3): `bounded == true` for both worker settings, equal rows.
  - `an_error_past_the_stop_or_on_an_untracked_delta_does_not_fail_the_walk`: a commit after the point where `tracked` is empty, or an untracked delta, whose blob is deleted: the sequential walk succeeds and so does the parallel one with equal rows (R4: errors surface only where the fold reaches them). If a blob cannot be corrupted cheaply, report it.
- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib derived::history` → the new tests fail to compile (`Workers` undefined).
- [ ] **Step 3: Implement** per E4b1-R4. Phase 1 (sequential): collect up to `batch` `(position, commit id)` pairs along the first-parent line, ending early at `stop`, at a root, or at a parent that cannot be read (recorded at its position, absent or error). Phase 2 (scoped threads, work split by position): per pair, the diff of the parent tree and the tree with `PATHSPEC`, and per non-deleted delta its `status_at` as a `Result`, or the position's absence or error. Phase 3 (sequential, in position order): the current loop body over those results; at the first absent position the walk is bounded; an error is returned only when the fold reaches it. Repeat while `tracked` is non-empty and the line goes on. `WALK_THREADS_MAX = 8` with its `cap-class` line; `WALK_BATCH = 256`.
- [ ] **Step 4: Run** the module's tests and `cargo test --lib derived::` → all pass, the existing history tests unchanged.
- [ ] **Step 5: Commit** `perf(identity): the history walk diffs first-parent commits in parallel batches (E4b-1 Task 1)`.

### Task 2: Schema v3: inputs digest, problem origin, one history row

**Files:** Modify `schema.rs`, `build.rs`, `history.rs` (`settle` writes `one = 1`).

**Interfaces:**
- Produces: `SCHEMA_VERSION = 3`; `BuildInput::inputs_digest(&self, parser_version: &str) -> anyhow::Result<String>` (E4b1-R6); every build stores it in `checkout.inputs_digest`, the LAST column of `checkout`, computed with the `Parser` the build was given; `ProblemRow` carries `origin: Option<String>` and every build fills it (index problems `None`; `entry_unparsed`, `augmentation_unparseable`, `sidecar_invalid`, `sidecar_missing` the document's `rel_path`).

- [ ] **Step 1: Failing tests:**
  - `schema.rs` `a_version_two_file_is_emptied_and_rebuilt`: a file made with `V2_SCHEMA_SQL` (the DDL of `4fea971a1`, copied as a constant beside `V1_SCHEMA_SQL`) and one row is opened: `user_version` is 3, the tables are empty, `checkout` has `inputs_digest` as its last column. And `history_meta_holds_one_row`: a second insert with `one = 1` fails.
  - `build.rs` `the_inputs_digest_follows_each_input`: digests of one commit are equal across two calls; each differs when `.codescout/librarian.toml`, `.codescout/key-space.toml` or `.codescout/repo.toml` changes in a later commit, and when the `parser_version` argument differs; a commit changing only a document keeps it.
  - `build.rs` `every_problem_row_names_its_origin`: a fixture with an invalid key, a duplicate key, an unparsed entry document and a missing sidecar: `origin` is NULL for the first two and the document's path for the others.
- [ ] **Step 2: Run** → fail.
- [ ] **Step 3: Implement.** Extend `open`'s doc comment and its emptying rule to version 2. Keep `DUMP_EXCLUDED_*` as they are (the new columns are dumped). The existing tests that pin the shape this task changes are edited as E4b1-R3 lists (`the_dump_leaves_out_the_clone_identity_columns`: its `INSERT INTO checkout` names five columns and its expected dump row gains the digest; `the_checkout_row_is_the_only_place_a_path_appears`: the row length 3 becomes 4; the version-1 emptying test's expected `user_version`; the `refuse_older` text); list each edit in the report.
- [ ] **Step 4: Run** `cargo test --lib derived::` → pass.
- [ ] **Step 5: Commit** `feat(identity): derived schema v3: inputs digest, problem origin, one history row (E4b-1 Task 2)`.

### Task 3: The refresh plan

**Files:** Create `src/librarian/derived/changes.rs`; modify `scan.rs`, `build.rs`, `mod.rs`.

**Interfaces:**
- Consumes: `checkout.inputs_digest`, `problem.origin` (Task 2); `worktree::Layer`.
- Produces: `pub enum FullReason { Build, NoCheckout, InputsChanged, CommitUnreadable, UnspellablePath, BaseMoved, IndexChanged }`; `pub enum RefreshWork { Full(FullReason), Incremental { reread: usize } }` (`Copy`, `Default` = `Full(Build)`) as `BuildReport.work` (`BuildReport` derives `Copy`); `pub(super) struct Base { commit_sha: String, inputs_digest: String, layer: Vec<(String, String, Option<String>)> }`; `pub(super) enum RefreshPlan { Full(FullReason), Incremental { base: Base, paths: BTreeSet<String> } }`; `pub(super) fn plan(conn: &Connection, input: &BuildInput, parser: &Parser, layer: &Layer) -> anyhow::Result<RefreshPlan>` (one read transaction; the digest is `input.inputs_digest(parser.version)`); `pub(super) fn scan_paths(repo, commit, space, paths: &BTreeSet<String>) -> anyhow::Result<Vec<ScannedFile>>` (the classification of `scan_commit`; a path the commit holds as no blob and no link is absent from the result; every path it is given is valid UTF-8 without `\` or U+FFFD, because `plan` goes Full for any other).
- Until Task 4 wires them, `plan`, `Base`, `RefreshPlan` and `scan_paths` carry `#[cfg_attr(not(test), expect(dead_code, reason = "wired by E4b-1 Task 4"))]`; Task 4 removes the attributes.

- [ ] **Step 1: Failing tests** in `changes.rs`:
  - `plan_names_each_full_reason`: an empty index → `NoCheckout`; a rules edit → `InputsChanged`; a different parser version → `InputsChanged`; a stored `commit_sha` of a commit the object store no longer holds → `CommitUnreadable` (named `a_stored_commit_that_is_gone_plans_full`); a stored commit whose tree object is gone → `CommitUnreadable`.
  - `an_unspellable_path_plans_full`: a commit adding `a<0xFF>.md` (a non-UTF-8 leaf name), a directory with a non-UTF-8 name, `a<U+FFFD>.md`, and `a\b.md` (a backslash name): each → `Full(UnspellablePath)`; a stored layer row of such a name does the same.
  - `plan_lists_exactly_the_changed_paths`: from a built commit to one that edits `a.md`, adds `b.md`, deletes `c.md`, renames `d.md` to `e.md` and edits `notes.txt`: paths = `{a.md, b.md, c.md, d.md, e.md}`.
  - `layer_paths_on_either_side_are_listed`: stored layer `{x.md}`, new layer `{y.md}`, same commit → `{x.md, y.md}`.
  - `an_edited_sidecar_alone_marks_its_document`: a document declaring `docs/s.yaml`; a commit editing only `docs/s.yaml` → `{the document}`; the same for a sidecar that was missing and is added (found through the `sidecar_missing` row); and for a missing sidecar whose path becomes a directory (a commit adding `docs/s.yaml/x.txt`) and the reverse.
  - `scan.rs` `scan_paths_classifies_as_scan_commit`: for every path `scan_commit` gives with a valid spelling (a regular file, a symlink, a non-UTF-8 file body, a path outside the key space), `scan_paths` gives the equal `ScannedFile`; a directory path and a missing path give nothing.
- [ ] **Step 2: Run** → fail.
- [ ] **Step 3: Implement** per E4b1-R6 and R7. The tree diff is git2's tree-to-tree diff without rename detection over every path, paths read as bytes.
- [ ] **Step 4: Run** `cargo test --lib derived::` → pass; `cargo clippy --all-targets -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(identity): the refresh plan: full with a reason, or the changed paths (E4b-1 Task 3)`.

### Task 4: The proportional write for document-local rows

**Files:** Create `src/librarian/derived/refresh.rs`; modify `incremental.rs` (`update_with`, a per-path cache function), `worktree.rs` (`update_with_working_tree`), `build.rs` (`rebuild_from` sets `work` and the digest), `identity/index.rs`, `reader.rs` (`Refresh::Updated { history, work }`).

**Interfaces:**
- Consumes: Task 3's `plan`, `scan_paths`, `RefreshWork`.
- Produces: `pub(super) fn refresh(conn: &mut Connection, input: &BuildInput, parser: &Parser, layer: &Layer, changes: Option<ChangeCounts>) -> anyhow::Result<BuildReport>` and `pub(super) fn refresh_between(conn, input, parser, layer, changes, between_plan_and_write: &dyn Fn()) -> anyhow::Result<BuildReport>` (`refresh` calls it with a no-op; the test seam of E4b1-R17); `KeyIndex::from_tokens(this_repo: RepoName, docs: impl IntoIterator<Item = (String, Vec<String>)>) -> KeyIndex`, with `build` calling it on `(rel_path, defined_tokens(&text))`; a per-path parse-cache function in `incremental.rs` (E4b1-R18). In a proportional refresh the report's counts are the table totals after the write (E4b1-R16); `work = Incremental { reread: <paths reread> }`.

- [ ] **Step 1: Failing tests** in `refresh.rs` (each compares `dump_all` with that of a fresh index refreshed once to the same commit and layer, and asserts `report.work`):
  - `a_body_edit_rewrites_only_its_document`: 60 documents with several chunks each; a commit editing one document's body → `Incremental { reread: 1 }`, dump-equal, and `conn.total_changes()` grows by less than the row count of the 59 untouched documents.
  - `a_working_tree_edit_and_its_revert_refresh_proportionally`: edit, refresh, revert, refresh: both `Incremental`, both dump-equal.
  - `a_reset_to_an_unrelated_commit_refreshes_proportionally_and_equal`: stored commit X, new `HEAD` an orphan commit with the same documents but one edited → `Incremental`, dump-equal.
  - `an_edited_sidecar_alone_refreshes_equal`.
  - `the_parse_cache_holds_exactly_the_documents_after_a_proportional_refresh`: `(sha256, rel_path)` of `parse_cache` = that of `document`.
  - `a_plan_made_before_another_refresh_falls_back_to_full`: with `refresh_between`, the closure refreshes the same database to another state after the plan and before the write → `Full(BaseMoved)`, dump-equal to the target.
  - `a_refresh_whose_target_another_writer_already_wrote_commits_nothing`: the closure refreshes the database to the call's own target → `Incremental { reread: 0 }`, no row written, dump-equal.
  - `the_history_walk_never_runs_inside_the_write_lock`: a test hook (or a second connection that takes `BEGIN IMMEDIATE` while the history step runs) shows the lock is not held during `reusable`/`extend`/`walk`; if no cheap hook exists, assert by a second connection's `BEGIN IMMEDIATE` succeeding from inside a `between_plan_and_write` closure and report how the walk phase was checked.
  - `an_index_input_change_runs_full_until_task_5`: adding a document → `Full(IndexChanged)`, dump-equal.
  - `index.rs` `from_tokens_resolves_as_build`: for a fixture with collisions, a folder index, owned tokens and an invalid key, `resolve` of 12 references and `problems()` are equal between `build` and `from_tokens`.
- [ ] **Step 2: Run** → fail.
- [ ] **Step 3: Implement** per E4b1-R6, R7, R8, R9 (the `IndexChanged` fallback), R13, R16, R18. The proportional write: read the new state of each path (`layer.removed` → absent; `layer.upserts` → that file; else `scan_paths`), parse or take from the cache outside the transaction, run the history step outside the transaction (R13), then under `BEGIN IMMEDIATE` check the base, delete the paths' rows in `document`, `entry`, `event`, `entry_doc`, `edge`, `chunk`, `augmentation`, `skipped` and their `problem` rows by `origin`, insert the new rows with `store_document`, update the `checkout` row (root, commit, digest), replace `worktree_layer`, update the cache rows of those paths, run `settle`, count, commit. Remove Task 3's `expect(dead_code)` attributes. Existing tests that name `Refresh::Updated { history }` gain the new field (R3 lists the one struct literal).
- [ ] **Step 4: Run** `cargo test --lib derived::` → pass, existing dump-equality tests unchanged.
- [ ] **Step 5: Commit** `perf(identity): a refresh rewrites only the changed documents' rows (E4b-1 Task 4)`.

### Task 5: Re-resolve the rows that depend on the key index

**Files:** Modify `refresh.rs`, `build.rs` (remove `FullReason::IndexChanged`).

**Interfaces:**
- Consumes: Task 4's `refresh`, `KeyIndex::from_tokens`.
- Produces: no new interface; `IndexChanged` and Task 4's test that names it are gone, and every refresh with a readable base, an equal digest and spellable paths is `Incremental`.

- [ ] **Step 1: Failing tests** in `refresh.rs`:
  - `index_changes_reach_unchanged_documents`, four cases, each `Incremental` and dump-equal: a new document defines the key an unchanged document cites (`unknown_key` → `file`); a second document takes that key (`file` → `key_collision`); a `README.md` appears in a folder (unchanged documents' `owner_key` and an owned-token `entry` edge change); a section `## T-9 — x` is appended to a ledger an unchanged document cites as `[[ledger:T-9]]` (`undefined_token` → `entry`).
  - `random_edit_sequences_refresh_equal_to_a_fresh_index`: a seeded linear congruential generator (no new dependency), three seeds, 40 steps each, drawn from: add, delete, rename or body-edit a document; append or remove an entry section; add or remove a folder `README.md` (also an invalid or colliding one); add a document whose key collides; add a document with an invalid key (`Bad Name.md`, a hex-shaped key: its tokens still count as definers); turn a `.md` into a symlink and back; edit a sidecar; add or remove an `augmentation` declaration; add, move or remove an `## Events` event section; make a document an entry document (an `entry_kind` in its frontmatter) or stop it being one; edit or revert a file in the working tree, and create a conflicted one; commit. After every step: one refresh of the kept index, then `assert_eq!(dump_all(kept), dump_all(fresh))` with the step and seed in the message.
  - `index.rs` `stored_entry_rows_give_the_same_index_as_the_texts`: build a derived index from a fixture holding a repeated token, an invalid-key document that defines a token, and a document with no entry sections; read `(rel_path, tokens)` back the way the refresh reads them (`read_index_input` or its name in the code) and assert the `KeyIndex::from_tokens` over them resolves and reports problems equal to `KeyIndex::build` over the texts (the existing `from_tokens_resolves_as_build` is tautological since `build` calls `from_tokens`; keep it or fold it into this one).
- [ ] **Step 2: Run** → the four cases fail on `Full(IndexChanged)`.
- [ ] **Step 3: Implement** per E4b1-R9 inside the same write transaction, after the reread paths are stored.
- [ ] **Step 4: Run** `cargo test --lib derived::` → pass.
- [ ] **Step 5: Commit** `perf(identity): a refresh re-resolves only the rows the key index decides (E4b-1 Task 5)`.

### Task 6: Seed a linked worktree from the main checkout

**Files:** Create `src/librarian/derived/seed.rs` (the main index path and the target path are arguments from `open_fresh`, so `reader.rs` keeps the only production names of `derived_catalog_in`, and the tripwire allowlist needs no new file); modify `reader.rs`, `mod.rs`.

**Interfaces:**
- Produces: `pub(super) enum Seeded { Seeded, NotLinked, TargetExists, NoSource, SourceUnusable(&'static str), Failed(String) }`; `fn seed_from_main(repo: &git2::Repository, root: &Path, catalog_of: fn(&Path) -> PathBuf) -> Seeded` and `fn seed_from_main_with(repo, root, catalog_of, between_copy_and_link: &dyn Fn()) -> Seeded` (E4b1-R17), called by `open_fresh` after the guard and before `schema::open`, its result logged at `info`; `#[cfg(test)] fn open_fresh_with(git_root: &Path, seeding: bool)`.

- [ ] **Step 1: Measure the copy** (decides R10's mechanism): on an index built from a `/dev/shm` clone of this repository (`CODESCOUT_MEASURE_REPO` pattern of `measure_refresh_timings`), time `VACUUM INTO` from a read-only connection, then the backup API with `rusqlite`'s `backup` feature in a scratch branch of the file. Record both and the file size in the report; over 150 ms for `VACUUM INTO` → use the backup API (R10), and say so.
- [ ] **Step 2: Failing tests** (real linked worktrees via `testkit::linked_worktree`):
  - `a_new_linked_worktree_is_seeded_and_refreshes_proportionally`: main built at `HEAD`; a worktree at `HEAD` → `Seeded`, then `open_fresh` reports `Updated { work: Incremental { reread: 0 }, history: Reused }` and its dump equals a fresh index of the worktree.
  - `a_worktree_behind_the_seed_refreshes_equal`: worktree at `HEAD~1` → `Seeded`, dump-equal to a fresh index of the worktree.
  - `no_seed_when_the_source_cannot_serve`: the main checkout itself (`NotLinked`); no main index (`NoSource`); a source at `user_version` 2 (and its bytes, with its `-wal`, unchanged afterwards: the source is never opened read-write nor emptied) or a symlinked source (`SourceUnusable`); an existing target (`TargetExists`); a worktree of a bare repository (`NoSource`). In each case `open_fresh` still succeeds and is dump-equal.
  - `no_seed_over_a_stale_wal`: a target directory holding `derived.db-wal` and `derived.db-shm` but no `derived.db` → `TargetExists`, nothing written, `open_fresh` succeeds.
  - `seeding_never_replaces_an_index_that_appeared_meanwhile`: with `seed_from_main_with`, the closure creates the target between the copy and the link → `TargetExists`, the target's bytes unchanged, no temporary file left.
  - `a_seed_taken_during_an_open_write_transaction_is_consistent`: the source holds an open write transaction with uncommitted inserts while seeding runs → the copy has none of them and opens as a valid index.
- [ ] **Step 3: Run** → fail.
- [ ] **Step 4: Implement** per E4b1-R10, R17.
- [ ] **Step 5: Run** `cargo test --lib derived::` and the integration tests `result_caps` and `inline_gates` → pass.
- [ ] **Step 6: Commit** `perf(identity): a new linked worktree copies the main checkout's index before its first refresh (E4b-1 Task 6)`.

### Task 7: A refused working-tree file is a skip, not a failed read

**Files:** Modify `src/librarian/derived/scan.rs` (`Skip::ReadRefused`, reason `read_refused`), `worktree.rs` (`read_present`, its doc comment and `read_layer`'s).

- [ ] **Step 1: Failing test** `worktree.rs` `a_refused_working_tree_file_is_skipped_and_the_rest_is_read`: a directory at a tracked `x.md` path (the door refuses it) beside an edited `y.md` → the refresh succeeds, `skipped` holds `(x.md, read_refused)`, `y.md` shows the edit, a second `open_fresh` is `Current`.
- [ ] **Step 2: Run** → fails with the door's refusal.
- [ ] **Step 3: Implement** per E4b1-R11; any exhaustive match on `Skip` gains the arm.
- [ ] **Step 4: Run** `cargo test --lib derived::` → pass.
- [ ] **Step 5: Commit** `fix(identity): one refused working-tree file no longer fails every read (E4b-1 Task 7)`.

### Task 8: Measurement and gate

**Files:** Modify `reader.rs` (`measure_refresh_timings`).

- [ ] **Step 1: Extend the measurement** with (e) a linked worktree at `HEAD` seeded by `open_fresh` itself (the seed copy timed apart, then the refresh after it), (f) a linked worktree at `HEAD~1` opened with `open_fresh_with(.., false)`, (g) a linked worktree at `HEAD~1` seeded; print `refresh` with its `work`; thresholds per E4b1-R12.
- [ ] **Step 2: Run** on a fresh `/dev/shm` clone of the branch tip carrying the ignore line: `CODESCOUT_MEASURE_REPO=<clone> scripts/with-slot.sh cargo test --release --lib measure_refresh_timings -- --ignored --nocapture`. Record all numbers in the report. A miss stops the plan.
- [ ] **Step 3: Gate** on the untouched tree: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` → FMT, CLIPPY, LEAN, DEFAULT and Python 0.
- [ ] **Step 4: Commit** `test(identity): refresh timings for the proportional and seeded paths (E4b-1 Task 8)`.

## After the last task (controller)

- Whole-branch review (Opus), one fix wave, scoped re-review (SDD skill).
- Landing at the operator's word: merge `integration/identity-e4-e8-20261117` into the branch if it moved, gate that exact commit, `git merge --ff-only` onto the integration branch, `scripts/worktree-remove.sh`, `git branch -d`. Never onto `experiments`; never a push.
- State doc `docs/research/2026-11-17-artifact-identity-plan-e4b1-execution-state.md`, memory `artifact-identity-state`, the session log.

## Open for the operator

- **A cold build still walks the whole history.** After Task 1 it is a few seconds on this repository; a far deeper repository pays in proportion. A backward trim of a descendant's history (case g) is not planned.
- The E4a questions stay open: a non-git project at E8; a read that writes `.codescout/derived.db` in a read-only-activated project.
