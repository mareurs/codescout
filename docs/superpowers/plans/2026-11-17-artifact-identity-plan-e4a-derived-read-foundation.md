---
id: '6f13bd84521304bc'
kind: plan
status: draft
title: 'Artifact identity Plan E4a: the derived read foundation, doc(get) and doc(find)'
owners:
- marius
tags:
- identity
- plan-e
- e4a
- read-flip
topic: artifact-identity
---

# Artifact identity Plan E4a: the derived read foundation, doc(get) and doc(find) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `<git root>/.codescout/derived.db` the source that `doc(get)` and `doc(find)` (structured, `scope=project`) read for a document's identity and metadata, kept current on every read, with the key shown in their output.

**Architecture:** A reader in `librarian::derived` opens the checkout's index and brings it to `HEAD` plus the working tree's changed markdown before each read (`update_with_working_tree`), after the checkout guard that `cutover build` uses. The git-history cache extends a stored walk by the new first-parent segment instead of walking the whole line again (15 s today). `doc(get)` and `doc(find)` take the document set, keys and metadata from the index; every fact the index does not hold yet (augmentation params, links, observations, events, provenance) is still read from the old catalog by the id E3's rule gives.

**Tech Stack:** Rust, rusqlite, git2, the existing `librarian::derived` modules (schema v2 from E2), `filter::eval`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ Goals G5, G6; § The catalog is derived; § Worktrees and machines; § Cutover). Inputs: Plan E scout `02d716631c64e393` (§ E4, § What the derived catalog lacks, § (e) rulings Q1-Q8), E2 state `82be9a55b2fe0746` (§ Measurements, § Known limits, § Duties), E3 state `770f15e408d7c647` (§ Duties for E4 and E7).

## Where E4a sits

The operator split the scout's E4 on 2026-11-17: **E4a** (this plan) is the reader foundation plus `doc(get)` and structured `doc(find)` at `scope=project`. Later plans: **E4b** the event and history readers (`event_list`, `state_at`, `timeline`, `workspace_state_at`, `context`, `status`, `graph`) and the other `find` scopes; **E4c** the consumers (`codescout doc` CLI with `resolve_doc_refs`, `constitution_check`, `goal_aggregation`, the companion hooks, `file-provenance.py`) and the removal of hex ids from output (G6); **E4d** `doctor` file-grain checks, the old link scanner's retirement and `audit_doc_refs` hex lint.

## Rulings made while writing this plan

Each ruling names what it costs if it is wrong. The executor records further rulings in the SDD ledger.

- **E4a-R1 Scope** (operator, 2026-11-17): as in "Where E4a sits".
- **E4a-R2 Branch** (operator, 2026-11-17): Q4 keeps E4..E8 off `experiments`. The old integration branch was deleted, so a new one is made: `integration/identity-e4-e8-20261117` from `experiments`. E4a lands on it by `git merge --ff-only`; nothing of E4a reaches `experiments` before the cutover window. Cost: the integration branch drifts from `experiments` and needs merges of `experiments` into it.
- **E4a-R3 Staged G6.** `doc(get)` and `doc(find)` items gain `key`; `id` and `abs_path` stay until E4c moves the consumers that read them (the goal hook reads `items[0].id`). Cost: agents copy hex ids a little longer.
- **E4a-R4 Chosen by construction, never by fallback.** `ToolContext.derived: DerivedSource` is `Checkout` in every production context and `Absent` by default in `TestToolContextBuilder`. With `Checkout`, a project whose `git_root` is not a git repository reads the old catalog, as now; any other failure of the reader is an error, never a silent switch to the old catalog. Cost: the existing old-path tests keep proving only the old path (each flipped behaviour gets its own derived-path test here); the non-git question goes to E8 (§ Open for the operator).
- **E4a-R5 Refresh on every read.** Each flipped call opens the index (no cached handle), checks it is current (checkout root, `HEAD`, parser version, working-tree layer), and runs `update_with_working_tree` when it is not. Cost: about 25-35 ms per read on a clean tree (E2: status 22.9 ms), about 1 s after an edit (E2: rebuild 925.7 ms).
- **E4a-R6 First build in the call.** A checkout without an index builds one in the first flipped call: one full history walk (15.0 s release on this repository). Cost: the first `get` in a new worktree is slow.
- **E4a-R7 History extension.** A stored, unbounded history of the same parser version whose commit lies on the new commit's first-parent line within `EXTEND_LIMIT = 2_000` steps is extended by the segment; anything else walks in full. `extend` reads the stored meta and rows in one read transaction (E4a-R20) and gives `None` past a backslash or non-UTF-8 name (E4a-R21). Cost: a branch switch, a reset, a rebase or `git commit --amend` pays a full walk.
- **E4a-R8 Old-catalog facts by the old id.** Augmentation, observations, links, entry links, latest event, provenance, the overlay hint, `entry_filter` and `augmented` keep reading the old catalog, by the id E3's rule gives for the document's path (the worktree row if the old catalog holds one, else `artifact_id_from_abs(<main or plain root>/<rel_path>)`). Cost: a document the old catalog lacks shows none of them (E4b and E6 move them).
- **E4a-R9 `find` on the derived path.** Flipped only for `semantic` absent and effective scope `project`. The widening hints (`more_in_repo`, `more_in_umbrella`) stay on the old catalog, where their counts agree with each other; `more_in_scope` and `hidden_archived` come from the derived set (a count of matches without the archived-hide clause, minus the matches with it); the unindexed-file hint is not computed (the working-tree layer covers the tree); the overlay dedup does not run (a worktree is its own checkout). Order: uncommitted documents first, then `updated_at` descending, then `rel_path` ascending (a total order, so pages are disjoint). Cost: on the derived path the widening hints describe the old catalog.
- **E4a-R10 Refusals on the derived path** name the checkout's committed files and working tree and never name `reindex`. The E3 refusals in `document_id_of` stay for the actions still on the old catalog, where `reindex` is still the remedy. This is the E3 duty "reword the reindex refusal" done where the index answers.
- **E4a-R11 Hex lint note** (Q7; E3 moved it here): a `get` whose `id` is 16-hex answers with `id_note`.
- **E4a-R12 The guard moves verbatim.** Its texts keep the word "build" (cutover tests assert them); the reader prefixes them. The E1 gap stays as it is: on a platform without a link count a hard link is not refused (`has_other_hard_links`). Cost: on Windows a read could write through a hard-linked `derived.db`.
- **E4a-R13 Tripwire edit** (E1-R9 names E4 as the plan that edits it): the allowlist of `only_the_cutover_uses_the_checkouts_catalog_path` gains `src/librarian/derived/reader.rs`, and its doc comment and name are updated.
- **E4a-R14 `get` resolves its own `id` (moved to Task 5).** `resolve_doc_refs` leaves `get`'s `id` as given only in the commit where `get` resolves it itself (Task 5), so no commit of the branch breaks `doc(get, id=<key>)`: Task 4 leaves `resolve_doc_refs` exactly as E3 left it. `key_fields` is unchanged, so the hand copy in `bundled/file-provenance.py` stays true.
- **E4a-R15 Times from history.** `created_at` and `updated_at` are milliseconds since the epoch from `doc_history.committed_at` (seconds × 1000): `updated_at` from the newest row, `created_at` from the `added` row. Each is `null` when there is no such row, and `created_at` is `null` whenever `history_meta.shallow = 1` (an `added` row at a shallow boundary is the graft commit, not a creation: E2 known limit). A document in `worktree_layer` carries `uncommitted: true`. **Amended 2026-11-17 by the spec amendment b6770f764 ("A git-history cache is a cache"):** for an entry document (a row in `entry_doc`) `created_at` is its frontmatter `created` date at 00:00:00 UTC in milliseconds; every other document's `created_at` and every `updated_at` stays a labelled cache value from `doc_history`; nothing may show `doc_history.status` or `doc_history.author` as the record. Applied in Task 6b.
- **E4a-R16 The CLI stays on the old catalog until E4c** (plan review [[test-escape-hardening:I-4]]). `open_ctx` (`src/cli/mod.rs:71`) builds its context with `build_tool_context` and calls `find::call` and `get::call` directly, so without a rule E4a would flip `codescout doc find|get` and the goal hook. `open_ctx` sets `derived = Absent` after building; a test pins it. Cost: the CLI shows no `key` until E4c.
- **E4a-R17 A repository opts in by the line committed in its `.gitignore`** (**amended 2026-12-30: the line in the checkout counts too, before its commit**, see `docs/superpowers/specs/2026-11-24-box-skeleton-first-call-design.md` § Amendment 2026-12-30; plan review [[test-escape-hardening:I-9]]; replaces the blanket reading of R4; **amended 2026-11-17 by the E4a fix wave, whole-branch review [[test-escape-hardening:I-1]]**). Opted in = the root `.gitignore` committed at `HEAD` holds the line `/.codescout/derived.db*` (trailing whitespace trimmed); the guard still requires git to ignore the files. `derived_checkout` is `Some` only then; a project whose repository has not committed the line (no cutover has run there), whose `HEAD` is unborn, or whose committed `.gitignore` is missing or not UTF-8 reads the old catalog, by construction and not as a fallback after a failure. What git ignores is not the test: libgit2's ignore rules also read `info/exclude` and the machine's global excludes, and a broader rule such as `/.codescout/*` ignores the four names without the line, so two clones at one commit could disagree on which store answers. A `Repository::open` failure other than `ErrorCode::NotFound`, or a `HEAD` or committed `.gitignore` git cannot read, is an error, not the old path. The guard in `open_fresh` still refuses a linked, tracked or unignored catalog path as an error. Cost: other repositories read the old catalog until the window commits the line (this repository has it since E1).
- **E4a-R18 A hex id keeps working** (plan review [[test-escape-hardening:I-5]]). `get` with a hex id: an old row outside this checkout's roots (and `main_root`) is served by the old path for that call (ids from `scope=umbrella|all` stay valid); a hex id with no old row is matched against `old_id_for` of the derived documents (one `rows_under` read per call), so an id copied from a derived `find` resolves. No match anywhere: the refusal "the document with id `<hex>` is not among this checkout's committed files and working tree" (it never names `reindex`: E4a-R10). A hex id whose path the index holds only in `skipped` (for any reason: `outside_key_space`, `symlink`, `not_utf8`) resolves to the old catalog for that call (`ReadResolution::OldCatalog`), so such a file of the checkout stays reachable.
- **E4a-R19 Filter parity on the derived path** (plan review [[test-escape-hardening:I-7]]). The JSON a document is matched as: `tags` and `owners` always present as arrays; a `None` scalar and a null time are absent keys, never `null`. `filter::eval_catalog` is `eval` with an ASCII-case-insensitive `prefix` (a flag threaded through `eval_leaf`; `eval` itself, used by `entry_filter`, is unchanged). Intended divergences from the SQL path, each pinned by a test: `rel_path` is matched as the repository-relative path (`eq` exact, `prefix` anchored, `contains` never matches an absolute path); `not` over an absent key is true; a mixed-type comparison matches nothing; a null time never matches a range. A differential test runs one fixture through both paths and asserts equal id sets where parity is intended.
- **E4a-R20 Concurrency and blocking** (plan review [[test-escape-hardening:I-3]], M-4, M-9). `extend` reads `history_meta` and the stored rows in one read transaction. A `HEAD` that moves during a refresh is a recoverable "HEAD moved during the read; retry". `open_fresh` runs on `tokio::task::spawn_blocking` and never with the `ctx.catalog` lock held (a first build takes 15 s and the mutex serialises every librarian call).
- **E4a-R21 Extension refuses a backslash or non-UTF-8 name** (plan review [[test-escape-hardening:I-2]], Task 1 review Important 2). `extend_within` returns `None` when the tree of the stored commit or of the new commit holds an entry whose name contains a backslash or is not valid UTF-8, at any depth and of any entry type, so the walk's per-path independence holds whenever an extension is made. Cost: a repository with such a name pays a full walk per new commit.
- **E4a-R22 No release before the window.** `DerivedSource::Checkout` has no switch: the integration branch must not be released before the cutover window (spec § Cutover: the export and the citation rewrite run before the read flip).
- **E4a-R23 Widening hints and `key` filters** (Task 6 review). On the derived path the old-catalog widening hints (`more_in_repo`, `more_in_umbrella`) are skipped for any filter naming a field SQL does not know (such as `key`), because the old SQL path would refuse that filter. On the derived path the unknown-field hint lists `key`, and the `rel_path` range refusal says the path is relative to the repository root; `rel_path` is relative to the git root also for a subdirectory project. A filter that `compile` refuses is refused on the derived path whatever the documents.

## Global Constraints

- The key is the lowercase filename stem matching `[a-z0-9]+(-[a-z0-9]+)*`; a folder index (`readme.md`, any case) takes its folder's name; a key of exactly 16 hex characters is refused. The derived `document.key` column already holds it: read it, never re-derive it.
- A 16-hex input (`identity::repo_name::is_hex16`) is accepted (Q7, E3 to E8). `[[repo/key]]` resolves only when `repo` is this repository's committed name. Paths are not ids.
- A refusal names its scope (`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`), never prints an absolute path or a row id, and is a recoverable error (`get_guide("error-handling")`), never `anyhow::bail!` for an input- or state-driven case.
- Q4 / E4a-R2: E4a lands on `integration/identity-e4-e8-20261117` only. Every E4a commit subject ends with `(E4a)` or `(E4a Task N)`.
- After Task 3 the production files that name `derived_catalog_in` or `DERIVED_CATALOG_REL` are exactly `src/cli/cutover.rs`, `src/librarian/derived/schema.rs`, `src/librarian/derived/guard.rs` (from Task 2: the moved guard's texts name the constant) and `src/librarian/derived/reader.rs`.
- Writes do not change: every write verb still writes the file and the old catalog as today. Only `get` (with `DerivedSource::Checkout`) and `find` (E4a-R9) read the index.
- `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`) is 57_574. E4a edits no tool description and no schema text.
- Tests build real git repositories (`derived::testkit`, the `git` helper); no mock of git or of the index.
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on an untouched tree (session log F-16). Targeted runs: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test …` (bug `3c5fa35d9d2754a7`).

## Review Focus

1. **Two sessions refresh one checkout's index at once** (two MCP servers in one checkout, the normal case here). Expect both calls to succeed and the stored index to dump equal to one update. Test: Task 3 `two_readers_refreshing_at_once_both_succeed`.
2. **`HEAD` moves by a reset or a rebase**, so the stored commit is not on the new first-parent line. Expect a full walk with rows equal to `walk` at the new commit. Tests: Task 1 `a_stored_commit_off_the_first_parent_line_is_not_extended` (`extend_within` gives `None`) and `a_reset_head_walks_in_full_and_equals_walk` (`rebuild` reports `Walked`, rows equal `walk`).
3. **Read after write without a commit:** `doc(create)` writes a file, then `get` by key and `find` with a status filter must see it. Tests: Task 5 `a_document_made_by_doc_create_is_got_by_its_key_before_any_commit` (drives `doc(create)`, then `get`), Task 6 `a_working_tree_status_edit_is_seen_by_the_filter`.
4. **A worktree session** reads its own files: a document deleted in the worktree is not found, and an edited one shows the worktree's title (closes E3-R6's gap for reads). Test: Task 5 `a_worktree_session_reads_its_own_checkout`.
5. **An unsafe index path** (a link at `.codescout/derived.db`, a tracked or unignored one): the read is refused with the guard's text and nothing is written. Test: Task 3 `a_linked_or_tracked_catalog_path_is_refused_and_nothing_is_written`.

## File structure

| File | Change | Responsibility |
|---|---|---|
| `src/librarian/derived/history.rs` | modify | `walk_from` (walk to an optional stop), `extend` |
| `src/librarian/derived/build.rs` | modify | `rebuild_from` uses `extend`; `BuildReport.history: HistoryWork` |
| `src/librarian/derived/guard.rs` | create | the checkout guard, moved from `src/cli/cutover.rs` |
| `src/cli/cutover.rs` | modify | calls the guard from `librarian::derived::guard` |
| `src/librarian/derived/worktree.rs` | modify | `layer_matches`; doc comment of `update_with_working_tree` |
| `src/librarian/derived/reader.rs` | create | `open_fresh`: guard, open, currency check, refresh |
| `src/librarian/derived/query.rs` | create | read-only row queries: `DocumentRow`, `document_at`, `documents_with_key`, `documents` |
| `src/librarian/derived/mod.rs` | modify | declares the three new modules |
| `tests/inline_gates.rs` | modify | tripwire allowlist (E4a-R13) |
| `src/librarian/tools/mod.rs` | modify | `DerivedSource`, `derived_checkout`, builder setter |
| `src/librarian/mod.rs` | modify | production contexts set `DerivedSource::Checkout` |
| `src/librarian/tools/doc_ref.rs` | modify | `classify`, `resolve_for_read`, `get` skip |
| `src/librarian/tools/get.rs`, `get_derived_tests.rs` | modify, create | the derived branch of `get` and its tests |
| `src/librarian/filter.rs` | modify | `check_allowed` |
| `src/librarian/tools/find.rs`, `find_derived.rs`, `find_derived_tests.rs` | modify, create | the derived page of `find` and its tests |
| `src/prompts/guides/librarian.md` | modify | one sentence: output carries `key` |

## Before Task 1: the branches (controller)

- [ ] `git branch integration/identity-e4-e8-20261117 experiments`
- [ ] `git worktree add .worktrees/e4a-derived-read-20261117 -b feat/e4a-derived-read-20261117 integration/identity-e4-e8-20261117`
- [ ] Post a session-bridge notice naming the new integration branch and Q4 (no E4+ commit on `experiments`).

---

### Task 1: Extend a stored history by the new segment

**Files:**
- Modify: `src/librarian/derived/history.rs` (`walk` at L100-222, `reusable` L327-341)
- Modify: `src/librarian/derived/build.rs` (`BuildReport` L205-216, `rebuild_from` L329-479: the `walked` block)
- Test: `src/librarian/derived/history.rs` tests module; `src/librarian/derived/incremental.rs` tests module

**Interfaces:**
- Produces: `pub(super) fn extend(conn: &Connection, repo: &git2::Repository, commit: &git2::Commit) -> anyhow::Result<Option<(History, usize)>>` (calls `extend_within` with `EXTEND_LIMIT`); `pub(super) fn extend_within(…, limit: usize) -> anyhow::Result<Option<(History, usize)>>` (the `usize` is the segment's commit count); `pub(super) const EXTEND_LIMIT: usize = 2_000`; `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)] pub enum HistoryWork { #[default] Walked, Reused, Extended { commits: usize } }` in `build.rs`; `BuildReport.history: HistoryWork`.

The algorithm, because the signature does not determine it:

1. Open ONE read transaction (selects only) that covers this step and step 4: `history_meta` and the stored rows are read in it, so a concurrent writer cannot pair one commit's rows with another's meta (E4a-R20). `None` unless `history_meta` holds one row with `parser_version = PARSER_VERSION`, `shallow = 0`, and `repo.is_shallow()` is false.
2. Walk first-parent ids from `commit` (reading commits only, no trees) until the stored `commit_sha` is met, at most `limit` steps. `None` when it is not met (not an ancestor on that line, or too far) or when it equals `commit` (that is `reusable`'s case).
3. `walk_from(repo, commit, Some(stored))`: today's `walk` loop, stopped before diffing the stored commit, returning the segment's rows (positions `0..k`), the `tracked` map as it stands at the stored commit, `bounded` and `k`. `walk` becomes `walk_from(repo, commit, None)`. A bounded segment gives `None`.
4. Splice: each stored row whose `rel_path` is a key of `tracked` is kept with `rel_path = tracked[rel_path]` and `walk_pos + k`; any other stored row is dropped. Before step 3, return `None` when the tree of the stored commit or of the new commit holds an entry name with a backslash or that is not valid UTF-8 (E4a-R21). The result is a `History` for `commit` with `shallow = false`.

This equals a full walk because the loop's work for one tracked path never depends on another path, and a path is dropped from `tracked` exactly where the full walk would stop following it.

- [ ] **Step 1: Write the failing tests** (in `history.rs` tests; build chains with the existing `chain` helper; the chain has a root `c0` that holds a, d and e, then `c1..c6`, one event each, and the stored points run `0..6`). Also add, with these names: `extending_a_history_past_a_backslash_name_gives_none` (`a\b.md` at the stored and the new commit: `None`, and `rebuild` equals `build_full`), `a_spelling_collision_at_the_stored_commit_is_not_extended` (`x/y.md` beside `x\y.md`, the second deleted at the head: `None`, `rebuild` equals `walk`), `a_stored_history_replaced_mid_read_is_never_spliced` (a hook between the meta read and the rows read stores another commit's history from a second connection: the result is `None` or equals `walk`), `a_reset_head_walks_in_full_and_equals_walk` (at `rebuild` level: `HistoryWork::Walked`, rows equal `walk`).

```rust
// A chain c0..c5 with, in order: a.md modified; a.md renamed to b.md; c.md added; d.md deleted;
// d.md added again; e.md renamed onto the freed path a.md.
#[test]
fn extending_a_stored_history_equals_a_full_walk() {
    // for every stored point s in 0..5: store walk(c_s), then extend_within(.., c5, 2_000)
    // assert: Some((h, k)) with k == 5 - s, and sorted rows of h == sorted rows of walk(c5)
}
#[test]
fn a_stored_commit_off_the_first_parent_line_is_not_extended() {
    // stored at a side-branch commit merged into main as the SECOND parent -> None
    // stored at c3, extend to c1 (a reset to an ancestor) -> None
}
#[test]
fn a_bounded_or_older_parser_history_is_not_extended() {
    // UPDATE history_meta SET shallow = 1 -> None; SET parser_version = '0' -> None
}
#[test]
fn a_stored_commit_beyond_the_limit_is_not_extended() {
    // stored at c0, extend_within(.., c3, 2) -> None; extend_within(.., c3, 3) -> Some(k == 3)
}
```

In `incremental.rs` tests:

```rust
#[test]
fn an_update_to_a_descendant_extends_the_history_and_dumps_equal_to_build_full() {
    // build at c1; update to c3 -> report.history == HistoryWork::Extended { commits: 2 };
    // dump_all(conn) == dump_all(build_full at c3); an update to c3 again -> HistoryWork::Reused
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib derived::history derived::incremental`
Expected: compile errors naming `extend_within` and `HistoryWork`.

- [ ] **Step 3: Implement `walk_from`, `extend_within`, `extend`, `HistoryWork`; in `rebuild_from` choose `Reused` (reusable), else `Extended` (`extend` gave `Some`), else `Walked`, and set `report.history`.** `build_full` (`reuse_cache = false`) always walks. The walk and the extension both run before the write transaction, as the walk does now; `settle` is unchanged.

- [ ] **Step 4: Run the tests and see them pass**, plus `cargo test --lib derived::` (no other derived test changes).

- [ ] **Step 5: Commit**

```bash
git add src/librarian/derived/history.rs src/librarian/derived/build.rs src/librarian/derived/incremental.rs
git commit -m "feat(identity): extend a stored history by the new first-parent segment (E4a Task 1)"
```

---

### Task 2: Move the checkout guard into `librarian::derived`

**Files:**
- Create: `src/librarian/derived/guard.rs`
- Modify: `src/cli/cutover.rs` (`refuse_unsafe_catalog_path` L477-536, `refuse_unless_ignored` L556, `IGNORE_LINE`, `CATALOG_NAMES`, `has_other_hard_links`, `catalog_dir_is_the_checkouts`; the call sites at L604-605), `src/librarian/derived/mod.rs`, `tests/inline_gates.rs`

**Interfaces:**
- Produces: `pub(crate) fn refuse_unsafe_catalog_path(repo: &git2::Repository, git_root: &Path) -> anyhow::Result<()>` and `pub(crate) fn refuse_unless_ignored(repo: &git2::Repository) -> anyhow::Result<()>` in `librarian::derived::guard`, texts unchanged (E4a-R12).

- [ ] **Step 1: Move the six items (the five and `IGNORE_LINE`) and their direct unit tests** (the tests that call them by name, e.g. the permission-denied test near L2552) into `guard.rs`; `cutover.rs` imports them. Tests that go through `evaluate_build` stay in `cutover.rs`.
- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib cli::cutover derived::guard`. Make `CATALOG_NAMES` and `IGNORE_LINE` `pub(crate)` (the cutover tests that stay use them). The moved `refuse_unless_ignored` names `DERIVED_CATALOG_REL` in its texts, so add `src/librarian/derived/guard.rs` to the allowlist of `only_the_cutover_uses_the_checkouts_catalog_path` now (do not route around the tripwire with a literal: its doc comment names that blind spot), `git add` the new file (the tripwire reads `git ls-files`), and run `cargo test --test inline_gates only_the`. Expected: the same tests pass as before the move, none lost (compare the counts).
- [ ] **Step 3: Commit** `refactor(identity): the checkout guard lives in librarian::derived (E4a Task 2)`.

---

### Task 3: The reader: open, check, refresh

**Files:**
- Create: `src/librarian/derived/reader.rs`, `src/librarian/derived/query.rs`
- Modify: `src/librarian/derived/worktree.rs`, `src/librarian/derived/mod.rs`, `tests/inline_gates.rs` (L705-724)

**Interfaces:**
- Consumes: Task 1 `HistoryWork`; Task 2 guard; `schema::open`, `derived_catalog_in`, `update_with_working_tree`, `BuildInput::from_commit`.
- Produces:
  - `pub(crate) struct Fresh { pub conn: rusqlite::Connection, pub root: PathBuf, pub refresh: Refresh }`
  - `#[derive(Debug, PartialEq, Eq)] pub(crate) enum Refresh { Current, Updated { history: HistoryWork } }`
  - `pub(crate) fn open_fresh(git_root: &Path) -> anyhow::Result<Fresh>` (state-driven refusals are `RecoverableError`)
  - `pub(super) fn layer_matches(conn: &Connection, repo: &git2::Repository, commit: &git2::Commit) -> anyhow::Result<bool>` in `worktree.rs`
  - `query.rs`: `pub(crate) struct DocumentRow { pub rel_path: String, pub key: Option<String>, pub kind: String, pub status: String, pub title: Option<String>, pub owners: Vec<String>, pub tags: Vec<String>, pub topic: Option<String>, pub time_scope: Option<String>, pub confidence: f64, pub uncommitted: bool, pub created_at_ms: Option<i64>, pub updated_at_ms: Option<i64> }`; `pub(crate) fn document_at(conn: &Connection, rel_path: &str) -> rusqlite::Result<Option<DocumentRow>>`; `pub(crate) fn documents_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>>` (rel paths, sorted); `pub(crate) fn documents(conn: &Connection) -> rusqlite::Result<Vec<DocumentRow>>`; `pub(crate) fn skipped_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>>` (rel paths in `skipped` with reason `outside_key_space` whose `key_of` is `key`). Times follow E4a-R15.

`open_fresh` in order: canonicalize `git_root`; open the repository and refuse unless its workdir is `git_root`; resolve `HEAD` (an unborn `HEAD` is refused: "this checkout has no commit yet, so it has no committed documents; commit once, then retry"); run the guard (`refuse_unsafe_catalog_path`, `refuse_unless_ignored`), its text prefixed with "the derived index of this checkout cannot be written: "; `schema::open(derived_catalog_in(git_root))`; it is current when `checkout` has one row with `root` equal to `git_root`'s text and `commit_sha` equal to `HEAD`, `history_meta` holds `parser_version = PARSER_VERSION`, and `layer_matches`; otherwise `update_with_working_tree` and `Refresh::Updated`. The guard runs before every open, because `schema::open` creates the file. A `HEAD` that moves between the read and the update (`update_with_working_tree` bails on a mismatch) is mapped to a recoverable "HEAD moved during the read; retry" (E4a-R20).

- [ ] **Step 1: Write the failing tests** (in `reader.rs`; a temp repository made with `testkit::git` so it has a working tree, with a committed `.gitignore` holding `/.codescout/derived.db*` as the cutover fixture does: the guard refuses otherwise, and only `an_unignored_catalog_path_is_refused` omits it)

```rust
#[test] fn a_first_open_builds_and_a_second_is_current()
    // Updated { history: Walked }, then Current; dump_all equals build_full at HEAD
#[test] fn a_new_commit_is_seen_and_extends_the_history()
    // commit one change -> Updated { history: Extended { commits: 1 } }; document_at has the new title
#[test] fn a_working_tree_edit_is_seen_without_a_commit()
    // edit a title -> Updated, document_at().title is new, .uncommitted; revert -> Updated, not uncommitted
#[test] fn an_untracked_markdown_file_is_a_document()
#[test] fn a_copied_index_from_another_checkout_is_rebuilt()
    // copy derived.db into a clone at another path -> Updated; checkout.root is the clone's root
#[test] fn an_index_from_another_parser_version_is_rebuilt()
#[test] fn a_linked_or_tracked_catalog_path_is_refused_and_nothing_is_written()
    // .codescout/derived.db a symlink to a file outside: refused, the message starts with
    // "the derived index of this checkout cannot be written: ", the target's bytes unchanged;
    // the same for a tracked derived.db
#[test] fn an_unignored_catalog_path_is_refused()
#[test] fn a_checkout_with_no_commit_is_refused_with_a_remedy()
#[test] fn two_readers_refreshing_at_once_both_succeed()
    // force overlap: a Barrier, plus a third connection holding BEGIN IMMEDIATE while both start, then released; run it from an ABSENT index (init_schema, the WAL switch) and from a built one; both Ok; dump equals one update_with_working_tree
#[test] fn created_at_is_null_in_a_bounded_history_without_an_added_row()
    // a real --depth 1 clone: a document created before the boundary has created_at_ms None (the graft's added row is not a creation), updated_at_ms Some
```

- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib derived::reader`. Expected: compile errors naming `open_fresh`.
- [ ] **Step 3: Implement `query.rs`, `layer_matches`, `open_fresh`.** `layer_matches` reuses `changed_markdown` and `read_layer` and compares `(rel_path, state, sha256)` sets with `worktree_layer`. Replace "Nothing in production calls this yet (E2-R16 …)" in `update_with_working_tree`'s doc with the caller's name (`reader::open_fresh`).
- [ ] **Step 4: Edit the tripwire** (E4a-R13): the allowlist already holds `guard.rs` (Task 2) and adds `src/librarian/derived/reader.rs`; rename the test `only_the_reader_and_the_cutover_use_the_checkouts_catalog_path` and say in its doc that E4a added the reader.
- [ ] **Step 5: `git add` the new files (the tripwire reads `git ls-files`), then run** the reader tests and `cargo test --test inline_gates only_the_reader`. Expected: PASS.
- [ ] **Step 6: Commit** `feat(identity): the derived reader opens, checks and refreshes a checkout's index (E4a Task 3)`.

---

### Task 4: Choose the source by construction; resolve a read target

**Files:**
- Modify: `src/librarian/tools/mod.rs` (`ToolContext` L85-132, `TestToolContextBuilder` L134-253), `src/librarian/mod.rs` (production contexts), `src/librarian/tools/doc_ref.rs` (`resolve_one` L76-151, `resolve_doc_refs`)
- Test: `src/librarian/tools/doc_ref.rs` tests module

**Interfaces:**
- Consumes: Task 3 `open_fresh`, `Fresh`, `query::*`.
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum DerivedSource { Checkout, Absent }`; `ToolContext.derived: DerivedSource`; `TestToolContextBuilder::with_derived_reads(self) -> Self`
  - `pub(crate) fn derived_checkout(ctx: &ToolContext) -> Result<Option<&CurrentProject>>`: `Some` when `ctx.derived == Checkout`, a current project exists, `git2::Repository::open(&project.git_root)` succeeds, and git ignores all four `CATALOG_NAMES` (E4a-R4, R17: a repository that has not opted in reads the old catalog; an open failure other than `ErrorCode::NotFound` is an error)
  - `pub(crate) enum Input { Hex(String), Document(Reference) }`; `pub(crate) fn classify(field: &str, text: &str) -> Result<Input>`: the validation half of today's `resolve_one`, refusals unchanged
  - `pub(crate) struct ReadTarget { pub rel_path: String, pub old_id: String, pub hex_input: bool }`
  - `pub(crate) fn resolve_for_read(ctx: &ToolContext, project: &CurrentProject, fresh: &Fresh, field: &str, text: &str) -> Result<ReadTarget>`
  - `pub(crate) fn old_id_for(ctx: &ToolContext, project: &CurrentProject, rel_path: &str) -> Result<String>`: E4a-R8's rule, used by `resolve_for_read` and by Task 6

Resolution: a key reads `documents_with_key`. One path resolves. Two or more: refused, "the key `<k>` does not name one document in this checkout: `<p1>`, `<p2>` share it; rename one of them" (no `reindex`). None: if `skipped_with_key` holds one, refused with E3's outside-key-space text; else refused with "no committed or working-tree document of this checkout has the key `<k>`; doc(action=\"find\") lists the keys". A hex id reads the old catalog row; its `abs_path` relative to `git_root`, or to `main_root` in a worktree session, is the `rel_path`, which `document_at` must hold; an unknown hex id, or one whose document this checkout does not hold, is refused with "the document with id `<hex>` is not among this checkout's committed files and working tree". `old_id` follows E4a-R8. A `[[repo/key]]` is accepted when `repo` equals `checkout.repo_name` and `name_source` is committed, with E3's refusal text otherwise. Hex ids follow E4a-R18: an old row outside this checkout's roots (and `main_root`) is served by the old path for that call; a hex id with no old row is matched against `old_id_for` of the derived documents, computed once per call from one `rows_under` read and not one query per document.

In `resolve_doc_refs`: when `action == "get"` and `derived_checkout(ctx)` is `Some`, `id` is left as given (E4a-R14).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_key_resolves_to_a_committed_document_the_old_catalog_lacks()
#[test] fn a_key_two_documents_share_is_refused_naming_both_and_not_reindex()
#[test] fn an_unknown_key_is_refused_naming_the_checkout()   // exact text above
#[test] fn a_key_outside_the_key_space_is_refused()
#[test] fn a_hex_id_resolves_through_its_old_row_to_the_same_document()
#[test] fn a_hex_id_this_checkout_does_not_hold_is_refused()
#[test] fn the_old_id_is_the_worktree_row_when_one_exists_else_the_main_id()
#[test] fn resolve_doc_refs_leaves_gets_id_alone_only_when_the_derived_read_is_active()
    // with_derived_reads: get's id unchanged, update's id still resolved; without: get's id resolved
#[test] fn a_project_that_is_not_a_git_repository_has_no_derived_checkout()
#[test] fn a_repository_that_does_not_ignore_the_catalog_has_no_derived_checkout()
#[test] fn a_hex_id_with_no_old_row_resolves_through_old_id_for()
#[test] fn a_hex_id_of_an_old_row_outside_this_checkout_uses_the_old_path()
#[test] fn open_ctx_yields_absent()
```

- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib tools::doc_ref`. Expected: compile errors.
- [ ] **Step 3: Implement.** `librarian/mod.rs:549` sets `Checkout`; `LibrarianAdapter`'s per-call context (`adapter.rs:686`) copies it from `self.ctx.derived`; `open_ctx` (`src/cli/mod.rs:71`) sets `Absent` after building (E4a-R16; a test pins it); every non-production literal gets `Absent`: `find.rs:1412`, `reindex.rs:3936`, `tests/audit_shards_cross_machine.rs:57`, `tests/librarian/audit_doc_refs/{corpus.rs:46,eval_on_codescout_self.rs:30,language_aware_classification.rs:41}`, `tests/librarian/reindex_concurrency.rs:151`, `tests/librarian/timemachine_smoke.rs:47`, `tests/link_scan.rs:37` (a `Checkout` there could build a 15 s index of this checkout). Tests that go through `build_tool_context_with` get `Checkout` and must use a temp project that is its own git repository (stray `.git` directories above a temp dir make `git_root` an ancestor repository: bug `3c5fa35d9d2754a7`).
- [ ] **Step 4: Run** the doc_ref tests and the full librarian lib tests (`cargo test --lib librarian::`). Expected: PASS, with no change to the existing E3 tests.
- [ ] **Step 5: Commit** `feat(identity): a read target resolves over the derived index (E4a Task 4)`.

---

### Task 5: `doc(get)` reads identity and metadata from the index

**Files:**
- Modify: `src/librarian/tools/get.rs` (`call` L292-908: the lookup block L316-497 and the `out` block L499-511)
- Create: `src/librarian/tools/get_derived_tests.rs` (declared from `get.rs` as `#[cfg(test)] mod get_derived_tests;`)

**Interfaces:**
- Consumes: Task 4 `derived_checkout`, `resolve_for_read`, `ReadTarget`; Task 3 `open_fresh`, `query::document_at`.

When `derived_checkout(ctx)` is `Some`: `resolve_doc_refs` now leaves `get`'s `id` as given (E4a-R14; add this four-line skip and the test `resolve_doc_refs_leaves_gets_id_alone_only_when_the_derived_read_is_active` here: Task 4 did not have them), then `open_fresh(project.git_root)`, `resolve_for_read(ctx, project, &fresh, "id", &a.id)`, which returns `ReadResolution::Checkout(ReadTarget)` or `ReadResolution::OldCatalog { id }` (the old catalog serves this call: take the old path with that id), and `document_at`. The subject of the rest of `call` is then `old_id` (for every old-catalog read, E4a-R8) and `git_root.join(rel_path)` (for the body read, through the read door as now). When it is `None`: resolve `a.id` with E3's `resolve_one` path, then today's code. The answer's head block on the derived path is `id` (= `old_id`), `key`, `abs_path`, `kind`, `status`, `title`, `owners`, `tags`, `topic`, `time_scope`, `created_at`, `updated_at` (E4a-R15), plus `uncommitted: true` when it applies. A hex input adds `id_note`: "`<hex>` is a 16-hex id; this document's key is `<key>`, so pass id=\"[[<key>]]\"" (omitted when the document has no key). The old-catalog "unknown artifact id …" text is not used on the derived path.

- [ ] **Step 1: Write the failing tests** (each builds a temp git checkout, an old catalog, and a context `with_derived_reads()` whose current project is the checkout)

```rust
#[tokio::test] async fn a_committed_document_the_old_catalog_lacks_is_got_by_its_key()
    // key, kind, status, title from the frontmatter; created_at == commit seconds * 1000; no augmentation
#[tokio::test] async fn a_working_tree_title_edit_is_shown_and_marked_uncommitted()
#[tokio::test] async fn a_document_made_by_doc_create_is_got_by_its_key_before_any_commit()   // Review Focus 3: drives doc(create), then get
#[tokio::test] async fn a_hex_id_gets_the_same_document_with_an_id_note()  // exact id_note text
#[tokio::test] async fn an_unknown_key_is_refused_without_naming_reindex()
#[tokio::test] async fn a_worktree_session_reads_its_own_checkout()        // Review Focus 4
    // edited title in the worktree -> worktree title; file deleted in the worktree -> refused
#[tokio::test] async fn old_catalog_facts_still_come_by_the_old_id()
    // an augmentation row on the old id -> "augmentation" present; observations with include_observations
#[tokio::test] async fn full_returns_the_working_tree_body()
#[tokio::test] async fn a_hex_id_copied_from_a_derived_find_is_got()
#[tokio::test] async fn a_hex_id_from_an_umbrella_find_is_still_got()
```

- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib tools::get`. Expected: the new tests fail; the existing `get.rs` tests pass (their contexts are `Absent`).
- [ ] **Step 3: Implement the derived branch.** Keep one downstream pipeline: build the subject (old id, file path, head block) on either path, then run the shared code. The derived branch builds an `ArtifactRow` (id = `old_id`, `abs_path` = `git_root/rel_path`, the metadata, `file_mtime` from the file's metadata) so `freshness`, `preview::extract` and `readme_table` run unchanged. `open_fresh` runs on `tokio::task::spawn_blocking` and with NO `ctx.catalog` lock held (E4a-R20).
- [ ] **Step 4: Run** `cargo test --lib tools::get tools::doc_ref tools::artifact`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(identity): doc(get) reads identity and metadata from the derived index (E4a Task 5)`.

---

### Task 6: `doc(find)` structured, `scope=project`, from the index

**Files:**
- Create: `src/librarian/tools/find_derived.rs`, `src/librarian/tools/find_derived_tests.rs`
- Modify: `src/librarian/tools/find.rs` (`PageItem` L82, the `rows` block L1004-1032, the overlay block, the item json L1077-1100), `src/librarian/filter.rs`

**Interfaces:**
- Consumes: Task 3 `query::documents`; Task 4 `derived_checkout`, `old_id_for`.
- Produces:
  - `pub fn eval_catalog(node: &FilterNode, entry: &serde_json::Map<String, Value>) -> Result<bool>` in `filter.rs`: `eval` with an ASCII-case-insensitive `prefix` (a flag threaded through `eval_leaf`; `eval` itself passes false and is unchanged for `entry_filter`)
  - `pub fn check_allowed(node: &FilterNode, extra: &[&str]) -> Result<()>` in `filter.rs`: the field gate and the `rel_path` range-op refusal of `compile`, with the same texts, applied to an AST that `eval` will run
  - `pub(super) fn derived_page(ctx: &ToolContext, project: &CurrentProject, filter: Option<&FilterNode>, limit: usize, offset: usize) -> Result<(Vec<PageItem>, usize)>` in `find_derived.rs` (the page and the total match count)
  - `PageItem` gains `derived: Option<DerivedFacts>`; `pub(super) struct DerivedFacts { pub key: Option<String>, pub uncommitted: bool, pub updated_at_ms: Option<i64> }`

`derived_page` (called with `base`, the filter before `apply_scope`, not `scoped_filter`, which carries `abs_path` prefix clauses; run on `spawn_blocking` with no catalog lock held): `open_fresh`; `documents`; `old_id_for` batched (one `rows_under` read per call); for each, a JSON object with the fields of `ALLOWED_FIELDS` plus `key` (E4a-R19: `tags` and `owners` always arrays; a `None` scalar and a null time are ABSENT keys, never `null`) (`id` = `old_id_for`, `abs_path` = `git_root` joined with `rel_path`, `rel_path` as stored); when the project is a subdirectory of `git_root`, keep only `rel_path`s under it; `check_allowed(filter, &["key"])`, then `filter::eval_catalog` (E4a-R19); sort by E4a-R9 (a null `updated_at` sorts after every dated document); count; slice. The `ArtifactRow` inside each `PageItem` carries `old_id`, `abs_path` and the metadata (its two `i64` times are 0; rendering reads `DerivedFacts` instead). On this path `more_in_scope` is computed from `derived_page`'s total and `count_deduped_main_ids` is skipped (E4a-R9, plan review [[test-escape-hardening:I-6]]). In `find::call`, take this page when `derived_checkout(ctx)` is `Some`, `a.semantic` is `None` and the effective scope is `Project`; skip the overlay dedup and the unindexed scan there; render `key` and, when set, `uncommitted`, and `updated_at` from `DerivedFacts` (null allowed). `augmented` keeps its old-catalog id list (E4a-R8); `kind`, `status`, `rel_path` lift and archived-hide reach the AST before `eval` as today. The cold-call `catalog` summary on this path counts the derived documents in scope (`total`, `by_kind`) and the old-catalog augmentation rows among their old ids (`augmented`).

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test] async fn committed_documents_the_old_catalog_lacks_are_listed_with_their_keys()
#[tokio::test] async fn a_working_tree_status_edit_is_seen_by_the_filter()   // Review Focus 3
#[tokio::test] async fn archived_documents_are_hidden_unless_asked_for()
#[tokio::test] async fn tags_contains_and_in_mean_membership()
#[tokio::test] async fn rel_path_contains_matches_and_a_range_op_is_refused_with_the_old_text()
#[tokio::test] async fn an_unknown_field_is_refused_and_key_is_accepted()
#[tokio::test] async fn equal_times_page_by_rel_path_and_pages_are_disjoint()
#[tokio::test] async fn a_subdirectory_project_lists_only_its_own_documents()
#[tokio::test] async fn semantic_and_wider_scopes_still_read_the_old_catalog()
    // scope="repo" lists an old-only row (no `key` field on it); semantic is not routed to derived_page
#[tokio::test] async fn augmented_true_keeps_documents_with_an_old_augmentation_row()
#[tokio::test] async fn a_cold_call_summary_counts_the_derived_documents()
#[tokio::test] async fn more_in_scope_counts_the_derived_total()   // 3 derived documents, 1 old row, limit 2 -> more_in_scope == 1
#[tokio::test] async fn filters_agree_with_the_sql_path_where_parity_is_intended()   // differential: one fixture through the old SQL path and derived_page; equal id sets for kind, status, tags, owners, title contains, title prefix (case-insensitive), topic eq; and each ruled divergence of E4a-R19 pinned: rel_path eq exact and relative, rel_path contains never matches the absolute path, ne/nin over an absent key, a null time under a range, mixed types
```

- [ ] **Step 2: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib tools::find filter::`. Expected: the new tests fail; the existing ones pass.
- [ ] **Step 3: Implement `check_allowed`, `derived_page`, the routing and the rendering.**
- [ ] **Step 4: Run** `cargo test --lib tools::find tools::get filter::`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(identity): structured doc(find) at project scope reads the derived index (E4a Task 6)`.

---

### Task 6b: `created_at` of an entry document comes from its frontmatter

**Files:**
- Modify: `src/librarian/derived/query.rs` (`DOCUMENT_SELECT`, the `created_at_ms` rule), its tests; `src/librarian/tools/get_derived.rs` (the cache-value comment)

**Interfaces:**
- Consumes: `entry_doc.created` (`%Y-%m-%d`, written by `build.rs` `entry_doc_of`); Task 3 `DocumentRow.created_at_ms`.
- Produces: no signature change.

- [ ] **Step 1: Write the failing tests** (in `query.rs` tests; a real build with an entry document and an ordinary document): `an_entry_documents_created_at_is_its_frontmatter_date` (`created: 2026-03-04` gives `created_at_ms == 1772582400000` whatever the history says, and also in a shallow clone), `an_ordinary_documents_created_at_still_comes_from_the_added_row`, `updated_at_is_still_the_newest_history_row_for_an_entry_document`.
- [ ] **Step 2: Run them and see them fail.** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib derived::query`.
- [ ] **Step 3: Implement** in `DOCUMENT_SELECT`: `created_at_ms` is the `entry_doc.created` date converted to milliseconds at 00:00:00 UTC when the document has an `entry_doc` row, else the current history rule. Say in the doc comment of `query.rs` and in the comment of `get_derived.rs` which values are record (the entry's frontmatter) and which are cache (everything from `doc_history`).
- [ ] **Step 4: Run** `derived::query`, `tools::get`, `tools::find`, then `librarian::` once. Expected: PASS.
- [ ] **Step 5: Commit** `feat(identity): an entry document's created_at is its frontmatter date, not the git history (E4a Task 6b)`.

### Task 7: Guide line, measurement, gate

**Files:**
- Modify: `src/prompts/guides/librarian.md` (§ Artifact Model, the `id` row)

- [ ] **Step 1: Guide.** In the `id` row, after "Input also takes a key or `[[key]]`", add "; `get` and `find` output show it as `key`". Follow `src/prompts/README.md` for caps and any version bump its rules require.
- [ ] **Step 2: Measure** (release build, a scratch clone of this repository outside the worktree): add `#[ignore] #[test] fn measure_refresh_timings()` in `reader.rs`, driven by `CODESCOUT_MEASURE_REPO`, printing (a) the first `open_fresh`, (b) a second (current), (c) after one new commit, (d) after one working-tree edit. Run `cargo test --release --lib measure_refresh_timings -- --ignored --nocapture`. Thresholds: (b) under 100 ms, (c) under 2 s, (d) under 2 s. A miss stops the plan: record the numbers and report; do not tune silently.
- [ ] **Step 3: Gate** on the untouched tree: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`. Expected: FMT, CLIPPY, LEAN, DEFAULT and Python all 0.
- [ ] **Step 4: Commit** `docs(identity): doc output carries key; refresh timings measured (E4a Task 7)`.

## After the last task (controller)

- Whole-branch review (Opus), one fix wave, scoped re-review (per the SDD skill).
- Landing: merge `integration/identity-e4-e8-20261117` into the branch if it moved, gate that exact commit, `git merge --ff-only` onto the integration branch (in a scratch worktree of it, never in the shared checkout), `scripts/worktree-remove.sh`, `git branch -d`. Never onto `experiments`; never a push.
- State doc `docs/research/2026-11-17-artifact-identity-plan-e4a-execution-state.md` (what landed, measurements, rulings, duties for E4b-E4d), memory `artifact-identity-state`, the session log.

## Open for the operator

- **Non-git projects (E8).** The spec makes committed files the only store. E4a reads the old catalog for a project with no git repository (E4a-R4). Before E8 deletes the old catalog, decide whether such projects lose the librarian or get a mode of their own.
- **Opt-in by ignore line (E4a-R17).** Another repository reads the derived index only after the cutover window adds `/.codescout/derived.db*` to its ignore rules. Say who adds the line, per repository.
- **No release before the window (E4a-R22).**
- **A read writes a file.** The refresh writes `.codescout/derived.db` in the checkout it reads, also in a project activated read-only. The file is git-ignored, derived, and checked by the guard. Recommendation: accept; a checkout where the write fails answers with the guard's or SQLite's refusal, not with old-catalog data.
