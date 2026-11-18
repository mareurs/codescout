---
kind: research
status: draft
title: Plan E4b-1 — execution state
owners:
- marius
tags:
- artifact-identity
- plan-e
- e4b1
- derived-refresh
topic: artifact-identity
time_scope: dated_snapshot
---

# Plan E4b-1 — execution state (LANDED 2026-11-18 on `integration/identity-e4-e8-20261117` at `d00e57297`)

Written 2026-11-18 by the controller session (SID 71d13fb6). The branch is based on `4fea971a1` (E4a, on the local branch `integration/identity-e4-e8-20261117`). It is not merged, not on `experiments` and not pushed: E4 to E8 stay off `experiments` until the cutover window (Q4). Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e4b1-derived-refresh.md` (doc id `3d15ddaff72748a7`; it lives on `experiments` only, so landing merges `experiments` into the branch first, as E4a did). Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Next: E4b-2 (event and history readers, `doc(find)` scopes `repo|umbrella|all`), not planned yet.

## What is on the branch

Twelve code commits plus two fix-wave commits, all eight tasks reviewed on Opus and a whole-branch Opus review ("merge-ready after the fix wave", no Critical or Important finding), then one scoped re-review of the fix wave (all addressed).

- Task 1: the history walk diffs in parallel batches of 256 with scoped threads (`history.rs`); the result equals the sequential walk, errors surface where the sequential walk would return them.
- Task 2: schema v3 (`schema.rs`): an inputs digest on `checkout`, `problem.origin`, one `history_meta` row. A v1 or v2 file is dropped and recreated; an older build refuses a v3 file (`refuse_if_newer`).
- Task 3: the refresh plan (`changes.rs`): `Full(FullReason)` or `Incremental { base, paths }` from a git2 tree diff, with the `FullReason`s `NoCheckout`, `InputsChanged`, `CommitUnreadable`, `UnspellablePath`, `BaseMoved`.
- Tasks 4 and 5: the proportional write (`refresh.rs`): plan outside the write transaction, base re-check under `BEGIN IMMEDIATE`, delete and reinsert only the reread paths' rows, then re-resolve every row the key index decides (owner keys, six edge kinds, origin-less problems) from stored tokens.
- Task 6: seeding (`seed.rs`): a new linked worktree copies the main checkout's index (source opened read-only, SQLite backup API, `sync_all`, `hard_link` that never replaces, temporary name removed) before its first refresh. Any failure falls back to a normal build.
- Task 7: a refused working-tree file is a `read_refused` skip, and a skip's reason is part of the layer's identity.
- Task 8: the ignored measurement `measure_refresh_timings` covers cases (a) to (g) and asserts that a seeded case took the seed.
- Fix rounds after the operator's decisions (2026-11-18): a one-time retry when the read door refuses a working-tree file (the swap race); a sweep of `derived.db.seed-<pid>-<nanos>` files (and their `-journal`/`-wal`/`-shm` siblings) that a dead process left in the worktree's `.codescout` (Linux only: liveness is read from `/proc` in this process's PID namespace; where `/proc` is absent nothing is swept); a seed that finds its temporary name already removed by another process counts it as removed instead of deleting the linked index.
- Fix wave: the random-edit model forces Full steps (key-space toggle, a `\` name); an `entry` `dst_key` change; a seed from a dirty main; the seed's temporary name must be ignored by git; two stale docs; the manual paragraph on seeding and the full-rebuild cost; bug file `docs/issues/2026-11-18-worktree-layer-io-error-names-the-absolute-path-its-module-doc-rules-out.md` (code not fixed).

## Measurements (release build, 64 cores, `/dev/shm` clones of this repository, 2877 `.md` files; three runs)

| Case | Result | R12 limit |
|---|---|---|
| (a) cold build | 5.52 to 5.56 s | 8 s |
| (b) current index | 33 ms | 100 ms |
| (c) one new commit | 121 to 127 ms | 300 ms |
| (d) one working-tree edit | 95 to 101 ms | 300 ms |
| (e) refresh after a seed at `HEAD` | 74 to 76 ms (seed copy alone 175 to 187 ms; both in one open 250 to 272 ms) | 300 ms |
| (f) `HEAD~1`, no seed | 5.34 to 5.43 s | 8 s |
| (g) `HEAD~1`, refresh after a seed | 2.86 to 2.91 s (seed alone 174 to 188 ms) | 8 s |

On a disk-backed (btrfs) checkout, one run: the seed copy alone took 410 to 424 ms, seed plus refresh (e) 482 ms, and (a) 7.0 s. R12 judges the `/dev/shm` run; the disk figures are information. The 150 ms line in R10 only selects the copy mechanism (`VACUUM INTO` measured 203 to 234 ms, so the backup API was used); the real budget is the seed plus the first refresh. The parallel walk was observed from outside only (CPU time about 20.5 s in 5.5 s wall, a peak of 10 threads), not by a counter in the code.

## Rulings

The full text with costs is in the plan ("Rulings made while writing this plan", E4b1-R1 to R18) and in the SDD ledger (PF-1 to PF-7, the R10 amendment, the final-review triage). The SDD workspace is kept in the main checkout's git-ignored `.superpowers/sdd/2026-11-17-artifact-identity-plan-e4b1-derived-refresh/`.

## Known limits and deferred findings

- A path whose name is not UTF-8, or holds `\` or U+FFFD, makes a refresh that touches it a full rebuild (`Full(UnspellablePath)`, about the cost of a cold build); the manual says so.
- A cold build still walks the whole history; a far deeper repository pays in proportion. A backward trim of a descendant's history is not planned.
- A crash during the seed copy leaves a full-size `derived.db.seed-<pid>-<nanos>` file; the next seed in that worktree sweeps it on Linux (not on a platform without `/proc`). Liveness is judged per PID namespace; a process alive in another namespace may look dead (a swept live temporary only costs that seeder a normal build).
- A process killed between the seed's `hard_link` and the unlink leaves the index with two links; the guard then refuses with an actionable text.
- The swap race in `read_present`: the read is retried once; a second refusal is a `read_refused` skip that heals on the next refresh. The retry does not repeat the `symlink_metadata` step, so an in-repo symlink swapped in inside that window is read through for one refresh.
- The random-edit model never generates non-UTF-8 or U+FFFD names, and alone misses two mutants (a kind-only `entry` comparison, skipping `ambiguous_token`); deterministic tests catch both.
- Can-wait minors (the full list is in the ledger): module cycles `refresh`<->`incremental` and `refresh`<->`worktree` (a `layer.rs` would cut two), the random model inside `refresh.rs` (about 600 of 2050 lines), `owner_key_of` extraction, edge-kind transition coverage, naming nits.
- The manual says "every refresh rebuilds the whole file" while such a file is uncommitted; this is true only when a refresh runs (an unchanged open is `Current`). The "few seconds" figure is the cold-build measurement above.

## Duties for E4b-2 to E8

- LANDED 2026-11-18 at the operator's word ("land and continue"). The branch tip was `ba5018df5`. `experiments` was merged in twice: the first merge `6d82f0914` had one conflict (`src/librarian/tools/find.rs`: `worktree_pairs` is `None` on the derived path, so both the SQL twin filter and the E4a-R9 rule hold), and its gate was red on `result_caps every_cap_constant_is_classified` because a peer's `8e4b0dac3` (the `cap-class` annotations in `src/tools/semantic/limit.rs`) had not yet reached `experiments`. The second merge `d00e57297` gated green (FMT, CLIPPY, LEAN 11567, DEFAULT 11665, Python 1873). `integration/identity-e4-e8-20261117` was fast-forwarded `4fea971a1` to `d00e57297` with `git fetch . <sha>:<ref>` (a ref update that refuses a non-fast-forward). Worktree removed with `scripts/worktree-remove.sh`; branch deleted (`-D`, after `merge-base --is-ancestor` showed it contained). Not pushed. Not on `experiments`.
- E4b-2 reads events and history through the same derived index; schema v3 is the base. Any new table must be listed where `holds_the_current_schema` and the v1/v2 migration tests look.
- Any new code that opens `derived.db` outside `reader.rs` must pass the path in as a function value or be named in the tripwire (`tests/inline_gates.rs`); `seed.rs` receives `catalog_of` from `reader.rs`.
- E8: a project without git is not supported. Where the derived index would be opened, the refusal text suggests `git init`.
- Fix `worktree.rs` `read_present`'s `ReadError::Io` bail (bug file above).

## Open for the operator

- Decided 2026-11-18 by the operator: every project must have git. A project without git gets a suggestion to run `git init`, not a derived index outside git (E8 duty: the activation and read paths say so; no non-git fallback).
- Decided 2026-11-18 by the operator: a read may write `.codescout/derived.db` for now, also in a project activated read-only; revisit when E4c settles the read-only contract.
- Cleaning the RAM-tier pool: the Task 8 implementer ran `with-slot.sh --slot ram-0 cargo clean -p codescout` (21 GiB) after the tier filled; the next build in that slot is cold.

## How E4b-1 ran

Subagent-driven: a fresh implementer per task, an Opus review per task, fix rounds that resume the implementer, scoped re-reviews, one whole-branch Opus review and one fix wave. The reviews found one real defect in code under review (a non-derived v3 file was seeded; fixed by `holds_the_current_schema`) and one equality hole (a `read_refused` and a `symlink` skip shared a layer row; fixed by comparing the stored skip reasons).

## Start here for E4b-2 (handoff for a clean context)

Read this section and the plan's rulings only; the rest of this document is E4b-1 history.

**Goal.** E4b-2 flips the event and history readers to the derived index: `event_list`, `state_at`, `timeline`, `workspace_state_at`, `context`, `status`, `graph`, and the other `doc(find)` scopes (`repo`, `umbrella`, `all`, which fan out over the checkouts the scan finds). `find`'s widening hints move with the scopes. Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Scope source: the Plan E scout, doc id `02d716631c64e393`, section "E4 — Structured read flip and the consumers", and the E4a state doc (`a680b3800e040a32`), "Duties for E4b to E8". E4c (CLI, `constitution_check`, `goal_aggregation`, companion hooks, G6 id removal) and E4d (`doctor`, link scanner, `audit_doc_refs`) come after and are not part of E4b-2.

**Where the code is.**
- E4a is on `integration/identity-e4-e8-20261117` at `4fea971a1`. E4b-1 is only on `feat/e4b1-refresh-20261117` (tip `ba5018df5`). E4b-2 builds on E4b-1's code, so it must start after E4b-1 lands on the integration branch, or branch from the E4b-1 tip. The operator has not yet said "land".
- What E4b-1 gives E4b-2: schema v3; `derived::reader::open_fresh` (guard, seed, `schema::open`, refresh) returning `Fresh` with `Refresh::Updated { history, work }`; `refresh_between` (proportional write); `changes.rs` plan (`Full(FullReason)` or `Incremental`); `seed.rs`; `history.rs` parallel walk; the `skipped` table with a `read_refused` reason; `dump_all` as the equality oracle (test only).
- Cost facts that bound a fan-out: a cold build of this repository takes about 5.5 s (disk: about 7 s), a refresh after one commit about 125 ms, a seeded new worktree about 250 ms (disk: 480 ms). `scope=all` over N checkouts without an index pays N cold builds; the server's `tool_timeout_secs` is 60 s and `doc` is not exempt (do not exempt it).

**Decisions that bind E4b-2.**
- Every project must have git; a project without it gets a `git init` suggestion (operator, 2026-11-18). A read may write `.codescout/derived.db` for now (operator, 2026-11-18).
- `doc_history` is read only as a labelled cache: nothing may show `doc_history.status` or `.author` as the record (spec amendment `b6770f764`). A bounded history (`history_meta.shallow = 1`) must not be read as fact for absent rows (E2 final review).
- E4 to E8 stay off `experiments` until the cutover window (Q4). Nothing is pushed without an operator ack that names the other sessions.
- `TOOL_SURFACE_CHAR_BUDGET` is 57_574 and is never raised; a description or schema edit is character-neutral or smaller, or re-measured with a log entry.
- Any new code that opens `derived.db` outside `reader.rs` takes the path as a function value or is named in the tripwire (`tests/inline_gates.rs`).

**E4a findings marked "can wait to E4b" that touch the readers** (E4a state doc, "Known limits"): `report.history` can say `Reused` after `settle` dropped the history; `history_meta` has no single-row constraint; an unknown stored `change_kind` walks with no log line; `read_stored` reads every row before the first-parent check; an extension reads H's tree twice; a shallow clone stays `Current` after `--deepen`; `is_current` vs `history::reusable` on a bounded index (state the trade-off, add one assertion); no reader test for a linked worktree or a bare repository; the `OldCatalog` race refusal names `reindex`; `derived_checkout` runs twice per `get`; the unfiltered `doc(find)` on the old path never reports `hidden_archived`; bug `3da0c4251d56a2b9` (find hints count main twins in a worktree session). Triage each into E4b-2 or later when planning.

**Process that worked (repeat it).** `superpowers:writing-plans` for the plan (measure first: W-16 in the session log), an Opus plan review, then `superpowers:subagent-driven-development`: ledger in a git-ignored workspace, a brief per task from `scripts/task-brief`, an Opus review per task from `scripts/review-package`, fix rounds that resume the implementer, one whole-branch Opus review, one fix wave. Reviewers load `codescout-companion:reconnaissance` (and `buddy:architecture-snow-lion` for design). Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on an untouched tree, on the exact commit that lands. Rules that bit: stage by exact path and run `git diff --cached --name-only` before `git commit -m … -- <paths>` (six peer paths are staged in the shared checkout; never unstage them); never `git stash`, never `--no-verify`; managed plan documents are edited with heading-addressed `edit_file` items; a worktree session must pass `workspace=<main root>` for tracker writes; `fmt-mine.sh` refuses some files as UNKNOWN (use `rustfmt --edition 2021`).
