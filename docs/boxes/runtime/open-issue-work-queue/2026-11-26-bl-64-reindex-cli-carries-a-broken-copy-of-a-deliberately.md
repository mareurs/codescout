---
kind: entry
status: done
title: 'BL-64: `reindex_cli` carries a broken copy of a deliberately removed DELETE'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-64
**Task:** `reindex_cli` is test-only and carries a broken copy of a DELETE deliberately removed for causing data loss
**Status:** done
**Status note:** **done** — `9f743091`, patch-id `92db5adf65b7a748`. Took (a) delete-the-block over (b) plumb-`force`: **both** `index_repo` call sites are test-only while `index_repo` is public API, so (b) was a semver break serving only tests, building a reference implementation nothing references. A comment now stands where the block was — that is the remedy, the hazard being a reader "fixing" the missing `%`. Regression test mutation-verified: **with** `%` FAILS, **without** `%` passes
**Bug:** [[2026-08-30-reindex-cli-carries-a-broken-copy-of-a-deliberately-removed-delete]]
**Phase:** 3

### BL-64 — `reindex_cli` carries a broken copy of a deliberately removed DELETE

**Status:** done — `9f743091`, patch-id `92db5adf65b7a748`. **Valid:** dated 2026-08-30

`docs/issues/archive/2026-08-30-reindex-cli-carries-a-broken-copy-of-a-deliberately-removed-delete.md`.

`src/librarian/mod.rs:392-398` still holds the pre-walk
`DELETE FROM artifact WHERE abs_path LIKE ?1` that `reindex.rs` removed from the real path
in `d482ca8a` for cascade-wiping augmentations through `ON DELETE CASCADE`. Its copy has
**no `%`**, and `LIKE` without a wildcard is equality — verified against SQLite directly —
so it matches zero rows. `force` reaches nothing else: `index_repo` takes no force
argument and hardcodes `index_repo_sync(…, false, false)`.

Harmless today, because the function is `#[cfg(test)]` and `codescout --help` lists no
`reindex` subcommand — checked against the shipped binary, not inferred from the source.

The hazard is what a future reader does to it. The block reads as an obvious missing-`%`
typo, and repairing the typo restores a cascade-delete of every augmentation under the
root. `reindex.rs`'s own comment records that arc — destructive DELETE, removed in
`d482ca8a`, then properly re-plumbed as `force_rewalk`. The CLI-named twin never left
stage one.

**Fixed 2026-08-30 — `9f743091`, patch-id `92db5adf65b7a748`.**

The record left (a) vs (b) genuinely open. One fact settled it that the bug file did not
have: **both** call sites of `index_repo` are test-only — `indexer.rs:1624` is inside
`#[cfg(test)] mod tests` (opening at `:707`) and `mod.rs:452` is inside `reindex_cli`,
itself `#[cfg(test)]` — while `index_repo` is public API via `lib.rs:39` → `mod.rs:24`. So
(b) was a semver-breaking signature change serving only test callers, to make a reference
implementation nothing references; the real path bypasses `index_repo` and calls
`index_repo_sync` directly. (a) touches only `#[cfg(test)] pub(crate)` code.

**The comment is the remedy, not the deletion** — the danger was always the next reader,
so the reasoning now stands where the block was, mirroring `tools/reindex.rs`.

`reindex_cli_never_wipes_augmentations_under_the_root` pins it, and the mutation matrix is
the result rather than the green tick: **with** `%` (the "typo fix") the test FAILS;
**without** `%` (the shipped code) it passes. It discriminates on the hazard, not on the
presence of a DELETE — and it confirms at runtime that the shipped statement was inert.
Two things stayed green under the failing mutation, which is why the assertion is on the
augmentation: the sibling `reindex_cli_indexes_repo`, and the test's own
`COUNT(*) == 1` — the count cannot see the wipe, because `id = sha256(abs_path)` means the
re-walk re-inserts the same row.

**Correction worth keeping:** the bug file's *Tests added* section said "if (a) is taken
there is nothing to assert; the deletion is the change." That was wrong. A deletion leaves
no artefact to assert on, but the **invariant it establishes** is assertable, and asserting
it is the only thing that stops the code returning. "Nothing to assert" is what a removed
guard always looks like from the inside.

One finding surfaced and deliberately not actioned: `index_repo` is `pub` on a `pub mod`
path with **no production caller at all**. Dead public API, not a defect — and removing it
would be semver-breaking for library consumers even though nothing here calls it.

Fix is (a) delete the block and the parameter, matching what the sibling actually did, or
(b) plumb `force_rewalk`/`force_embed` through `index_repo` — only 2 call sites. Not (c),
restoring the `%`.
