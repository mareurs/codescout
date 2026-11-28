---
id: a680b3800e040a32
kind: research
status: draft
title: Plan E4a — execution state
owners:
- marius
tags:
- artifact-identity
- plan-e
- e4a
- read-flip
topic: artifact-identity
time_scope: dated_snapshot
---

# Plan E4a — execution state (built and reviewed on `feat/e4a-derived-read-20261117`, not landed)

**LANDED 2026-11-17 on the local branch `integration/identity-e4-e8-20261117` as `4fea971a1` (fast-forward from `3cf62ee44`; the heading above is stale).** The worktree `.worktrees/e4a-derived-read-20261117` and the branch `feat/e4a-derived-read-20261117` are removed (the SDD ledger with every ruling and deferred minor is kept in the main checkout's git-ignored `.superpowers/sdd/2026-11-17-artifact-identity-plan-e4a-derived-read-foundation/`). Not on `experiments` and not pushed: E4 to E8 stay off `experiments` until the cutover window (Q4). Written 2026-11-17 by the controller session (SID 71d13fb6). Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e4a-derived-read-foundation.md` (the plan commit `3cf62ee44` is on `experiments`; the amended plan text lives on the branch). Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Inputs: the Plan E scout (research doc `02d716631c64e393`), the E2 state doc (`82be9a55b2fe0746`), the E3 state doc (`770f15e408d7c647`). Next after this: E4b (event and history readers), E4c (consumers and G6), E4d (doctor, link scanner, `audit_doc_refs`), then E5 to E8.

## What landed on the branch

`doc(get)` and structured `doc(find)` at `scope=project` (no `semantic`) read `<git root>/.codescout/derived.db` when `derived_checkout(ctx)` is `Some`: the index is brought to `HEAD` plus the working tree's changed markdown on every read, and the output carries `key` (`get` also `uncommitted` and `id_note` for a hex input). Everything the index does not hold yet (augmentation, links, observations, events, provenance, overlay hint, `entry_filter`, `augmented`) still comes from the old catalog by the old id. Writes do not change. The CLI stays on the old catalog (R16).

- Branch `feat/e4a-derived-read-20261117` (worktree `.worktrees/e4a-derived-read-20261117`, base `3cf62ee44`), 19 task commits, 3 fix-wave commits, then the merge of `experiments` as `c8b6ec1bf` (one conflict: `PARSER_VERSION`, resolved to "3" with both doc paragraphs). Not on `experiments`; the integration branch `integration/identity-e4-e8-20261117` (created from `3cf62ee44`) receives it by `--ff-only` only at the operator's word (Q4: E4 to E8 stay off `experiments` until the cutover window).
- Task 1 `61f75e991`, fix `1a7c6809b`: `history::extend` extends a stored first-parent walk by the new segment (one read transaction; `None` past a backslash or non-UTF-8 entry name; `HistoryWork` in `BuildReport`).
- Task 2 `518dd71ea`: the checkout guard moved to `derived::guard` (texts unchanged; `open_refusal` moved too in Task 3's fix).
- Task 3 `0942260ad`, `2836e8eb0`: `derived::reader::open_fresh` (guard, open, currency check, refresh; refusals recoverable and without an absolute path) and `derived::query`.
- Task 4 `c798e4f30`, `339e32d3b`: `DerivedSource`, `derived_checkout`, `ReadResolution`, `resolve_for_read`, `old_id_for`.
- Task 5 `975e9682b`: `doc(get)` (`tools/get_derived.rs`). Task 6 `4875edcdb`, `8044c8ce4`, `fa6ff2a3b`: `doc(find)` (`tools/find_derived.rs`, `filter::eval_catalog`, `check_allowed`). Task 6b `9a6e960df`: an entry document's `created_at` is its frontmatter `created` date (spec amendment `b6770f764`). Task 7 `9234f43fc`: guide line and the `measure_refresh_timings` test.
- Fix wave `b9efeaf3a` (internal callers no longer read a derived-path error as absent), `1afa14418` (opt-in by the line committed in `.gitignore`), `18d110a72` (refresh log, item-level dead-code expectations, test hardening, docs).
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on `4fea971a1` (the merge `c8b6ec1bf` plus one gate-repair commit): FMT 0, CLIPPY 0, LEAN 0 (11262 tests), DEFAULT 0 (11360 tests), Python 1842 passed, 487 s. The first gate on `c8b6ec1bf` had two reds in both Rust lanes, both integration tests that no implementer had run: `result_caps every_cap_constant_is_classified` (`EXTEND_LIMIT` had no `cap-class:` annotation: it now says `NOT_A_CAP`, past it the history is walked in full) and the tripwire `only_the_reader_and_the_cutover_use_the_checkouts_catalog_path` (the fix wave's `tools/testfixture.rs`, a `#[cfg(test)]` module whose whole file the scanner cannot excise, names the catalog constant: it is on the allowlist with a doc paragraph). Branch head `4fea971a1`.

## Measurements (release build, 64 cores, a `/dev/shm` clone of this repository, 2863 `.md` files)

- First `open_fresh` (builds, one full history walk): 18.3 s and 18.8 s (the plan said 15 s). The build is single-threaded.
- A second open (current): 31.6 ms and 32.9 ms. After one new commit: 1.84 s and 1.83 s (`Extended { commits: 1 }`). After one uncommitted edit: 1.82 s and 1.81 s. The plan's R5 said "about 1 s after an edit": the measured cost is 1.8 s, and it grows with the repository because `rebuild_from` rescans, reparses (cached by sha) and rewrites every derived table on every refresh.
- Thresholds of the plan were met (second open under 100 ms; commit and edit under 2 s) with about 9 percent margin on a fast machine.

## Rulings (the full text with costs is in the plan, "Rulings made while writing this plan", R1 to R23, and in the SDD ledger)

Made during the plan review and the build: R16 (the CLI stays old until E4c), R17 (opt-in by the root `.gitignore` line committed at HEAD; the guard still requires git to ignore the files), R18 (hex ids keep working: old rows outside the checkout and skipped files use the old path), R19 (filter parity on the derived path and its pinned divergences), R20 (one read transaction; blocking work on `spawn_blocking` with no catalog lock; errors with `{e}`), R21 (no extension past a backslash or non-UTF-8 name), R22 (no release before the cutover window), R23 (widening hints skipped for filters naming a field SQL does not know). Also: R14 moved to Task 5 (no commit breaks `get` by key); `hidden_archived` comes from the derived set; the derived unknown-hex refusal never names `reindex`; `PARSER_VERSION` is bumped on any change to a stored derived value.
The ledger (`.superpowers/sdd/2026-11-17-artifact-identity-plan-e4a-derived-read-foundation/progress.md`, git-ignored) holds every `Ruling:` line and every deferred minor; it is copied into the main checkout's `.superpowers/sdd/` when the worktree is removed.

## Known limits and deferred findings

- The refresh cost above, the 18 s first build inside the server's 60 s `tool_timeout_secs` (`tool_skips_server_timeout` does not exempt `doc`), and one index per worktree: the whole-branch review's [[test-escape-hardening:I-2]] and [[test-escape-hardening:I-3]]. E4b gates: seed a new worktree's `derived.db` from the main checkout's (the root mismatch forces an update that should reuse the parse cache and extend the history: measure it), and make a refresh proportional to the changed paths (commit-side cache keyed by blob oid, write only the rows the layer changed, build the key index from stored keys) before any other repository is flipped. Do not exempt `doc` from the tool timeout.
- A repository opts in only by the line committed in its root `.gitignore`; a line dropped in the working tree but still committed leaves it opted in, and the guard then refuses every `doc(get)` and `doc(find)` until the drop is committed or reverted: say so in the cutover guide. A repository that ignores the files through a broader rule (for example `/.codescout/*`, as the companion-plugin repository does) is not opted in.
- `get` over MCP shows `"key": null` when the file name gives no key; `find` omits it; the old-catalog paths show no `key` (non-git projects and repositories without the line): the guide sentence ("`get` and `find` output show it as `key`") must be true by the window (E4c).
- Whole-branch review triage (CAN WAIT to E4b): `report.history` can say `Reused` after `settle` dropped the history; `history_meta` has no single-row constraint; an unknown stored `change_kind` walks with no log line; `read_stored` reads every row before the first-parent check; an extension reads H's tree twice; a shallow clone stays `Current` after `--deepen`; `is_current` vs `history::reusable` on a bounded index (state the trade-off, add one assertion); no reader test for a linked worktree or a bare repository; `old_id_for` ignores a `//`-only row; a skipped file with no old row gets "not among this checkout's committed files"; the `OldCatalog` race refusal names `reindex`; `derived_checkout` runs twice per `get`; `doc_ref.rs` (1800+ lines, two resolvers) should split (`doc_ref/derived.rs`) so E8's deletion is mechanical; one door-refused working-tree file fails every `doc` read in the shared checkout (list it in `skipped` in E4b); `audit_doc_refs` returns Ok with a null `tracker_id` when its tracker write fails (surface a `tracker_error`); `load_backlog` and `load_tracker_params` read unparseable params as `Ok(None)`; in a worktree session the scans may write the main checkout's augmentation by the main row's id (R8).
- Bugs filed on the branch: the internal callers of `get` and `find` read a derived-path error as absent (fixed in `b9efeaf3a`; the direct-read option is noted in the bug file), and an unfiltered `doc(find)` never reports `hidden_archived` on the old path (the old path, open). Related and open: `3da0c4251d56a2b9` (find hints count main twins in a worktree session), `3c5fa35d9d2754a7` (stray `.git` directories under `/tmp` turn tests red on the default temp base; use `CODESCOUT_GATE_TMPFS_BASE=/dev/shm`).

## Duties for E4b to E8

- E4b: the event and history readers (`event_list`, `state_at`, `timeline`, `workspace_state_at`, `context`, `status`, `graph`) and the other `find` scopes; the refresh work above; read `doc_history` only as a labelled cache (nothing may show `doc_history.status` or `.author` as the record: spec amendment `b6770f764`); `find`'s widening hints move with the scopes.
- E4c: the CLI (`codescout doc`, it must call `resolve_doc_refs`), `constitution_check`, `goal_aggregation`, the companion hooks (`goal-stop-hook` reads `items[0].id`), `file-provenance.py`, and the removal of `id` and `abs_path` from output (G6); the `create` and `update` result shape must be settled with the lifecycle session (its test `creates_an_entry_from_the_schema_and_template` pins `["abs_path","id","key"]`); the old-path refusals that name `reindex` and the three tests that assert it.
- E4d: `doctor` file-grain checks, the old link scanner's retirement, `audit_doc_refs` hex lint. E5: reindex and vectors. E6: the write flip (read-after-write already works through the working-tree layer). E7: the overlay rule leaves `document_id_of` and `resolve_one`; `old_id_for`'s worktree branch goes. E8: the old catalog, `old_id_for`, `OldIds` and `ReadResolution::OldCatalog` are deleted; decide what a non-git project does.
- Merge note: `feat/entry-log-20261117` (peer, bumps `PARSER_VERSION` to "3" and reserves the `log` key) is already on `experiments` and merged into this branch; no further bump is needed for it.

## Open for the operator

- Landing on the integration branch is done (see the banner above). Still open: the cutover window, whether `experiments` itself is pushed, and the two questions below.
- A read writes `.codescout/derived.db` into the checkout it reads, also in a project activated read-only (the file is git-ignored, derived and guarded). Recommendation: accept.
- A non-git project keeps reading the old catalog until E8: decide whether it loses the librarian or gets a mode of its own.

## How E4a ran

Subagent-driven: Sonnet for the mechanical tasks (1, 2, 6b, 7) and Opus for the judgment tasks (3, 4, 5, 6) and for every review. An Opus plan review ran beside Tasks 1 and 2 and found 9 Important plan defects (among them: the CLI would flip, the opt-in rule, the filter parity table, the shallow `created_at`), all applied before Task 3. Task reviews found real defects in 1 (a torn read across the git walk; a spelling-collision counter-example), 4 (the unknown-hex refusal, an excluded document unreachable, the `get` skip breaking `get` by key at that commit) and 6 (`hidden_archived` from the old catalog); the whole-branch review found the one defect no task review could see: internal callers swallowing derived-path errors (data loss). The controller's own wrong belief ("nothing triggers the `get` skip yet") was caught by the Task 4 implementer. Peers: the identity-spec amendment (status history and authorship live in the entry file, not in git history) arrived during the build and became Task 6b; the lifecycle session was told that E4a does not change the `create` or `update` output.
