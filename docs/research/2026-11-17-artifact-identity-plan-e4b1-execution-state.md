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

# Plan E4b-1 — execution state (built and reviewed on `feat/e4b1-refresh-20261117` at `9eb121be2`, not landed)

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
- A crash during the seed copy leaves a full-size `derived.db.seed-<pid>-<nanos>` file that nothing sweeps (ignored by git).
- A process killed between the seed's `hard_link` and the unlink leaves the index with two links; the guard then refuses with an actionable text.
- The swap race in `read_present` (a file swapped while it is opened) is now a silent skip that heals on the next refresh.
- The random-edit model never generates non-UTF-8 or U+FFFD names, and alone misses two mutants (a kind-only `entry` comparison, skipping `ambiguous_token`); deterministic tests catch both.
- Can-wait minors (the full list is in the ledger): module cycles `refresh`<->`incremental` and `refresh`<->`worktree` (a `layer.rs` would cut two), the random model inside `refresh.rs` (about 600 of 2050 lines), `owner_key_of` extraction, edge-kind transition coverage, naming nits.
- The manual says "every refresh rebuilds the whole file" while such a file is uncommitted; this is true only when a refresh runs (an unchanged open is `Current`). The "few seconds" figure is the cold-build measurement above.

## Duties for E4b-2 to E8

- Landing: merge `experiments` into the branch, run the gate on that exact commit (`CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`; it ran green on `9e8226f08`, not on the fix-wave tip), `--ff-only` onto the integration branch, remove the worktree. Never onto `experiments`, never a push.
- E4b-2 reads events and history through the same derived index; schema v3 is the base. Any new table must be listed where `holds_the_current_schema` and the v1/v2 migration tests look.
- Any new code that opens `derived.db` outside `reader.rs` must pass the path in as a function value or be named in the tripwire (`tests/inline_gates.rs`); `seed.rs` receives `catalog_of` from `reader.rs`.
- E8: a project without git is not supported. Where the derived index would be opened, the refusal text suggests `git init`.
- Fix `worktree.rs` `read_present`'s `ReadError::Io` bail (bug file above).

## Open for the operator

- Decided 2026-11-18 by the operator: every project must have git. A project without git gets a suggestion to run `git init`, not a derived index outside git (E8 duty: the activation and read paths say so; no non-git fallback).
- A read that writes `.codescout/derived.db` in a project activated read-only (open since E4a).
- Whether to land the branch now (the gate must run on the merged commit first).
- Cleaning the RAM-tier pool: the Task 8 implementer ran `with-slot.sh --slot ram-0 cargo clean -p codescout` (21 GiB) after the tier filled; the next build in that slot is cold.

## How E4b-1 ran

Subagent-driven: a fresh implementer per task, an Opus review per task, fix rounds that resume the implementer, scoped re-reviews, one whole-branch Opus review and one fix wave. The reviews found one real defect in code under review (a non-derived v3 file was seeded; fixed by `holds_the_current_schema`) and one equality hole (a `read_refused` and a `symlink` skip shared a layer row; fixed by comparing the stored skip reasons).
