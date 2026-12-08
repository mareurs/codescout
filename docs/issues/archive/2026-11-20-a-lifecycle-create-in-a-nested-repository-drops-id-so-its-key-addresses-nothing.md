---
kind: bug
status: fixed
title: a lifecycle create in a nested repository drops id on the derived path, so its key addresses nothing on reads
tags:
- cluster/guard-narrower-than-its-name
closed: 2026-12-08
opened: 2026-11-20
owner: marius
related: []
severity: low
unverified: RESOLVED 2026-12-08. The candidate passed the full gate and was integrated into experiments.
---

# BUG: a lifecycle create in a nested repository drops id on the derived path, so its key addresses nothing on reads

## Summary

On an opted-in checkout, `doc(create)` in entry or collection mode answers `{key, rel_path, ...}` without `id` when the new file lies inside a nested repository below the session's git root. Git does not list files of a nested repository, so the derived index does not hold the file, and a read by the key it answered is refused. A write by key still resolves, because writes resolve over the old catalog's row until E6 (inferred from `document_id_of` in `src/librarian/catalog/cite_text.rs`, not measured).

## Class fit

The lifecycle branch of `written_names` asks one question to decide that git lists the new file: whether the ignore rules ignore it (`git_ignores`). The decision it stands for is "git lists this file", and the ignore rules are a subset of that: a file inside a nested repository is not ignored and still not listed. Unlike the class's members whose guard tests the wrong field, this guard tests the right repository's rules but at the wrong repository boundary.

## Symptom (Effect)

Fixture: an opted-in checkout with one committed file, `docs/seed.md`; `git init` in `docs/trackers/ledgers` (a nested repository the checkout does not track); a ledger readme at `docs/trackers/ledgers/d/readme.md`; then `doc(create)` of the entry `Pick X` in collection `d`, from a derived-path plain session of the checkout. Probe output (a temporary test in `src/librarian/tools/create_lifecycle_tests.rs`, removed after the run):

```
PROBE result: {"rel_path":"docs/trackers/ledgers/d/2026-11-20-pick-x.md","key":"2026-11-20-pick-x","collection":"d"}
PROBE listed entry: false readme: false all: ["docs/seed.md"]
PROBE is_path_ignored: Ok(false)
PROBE get by key: Err("`id`: no committed or working-tree document of this checkout has the key `2026-11-20-pick-x`; doc(action=\"find\") lists the keys")
```

The result has no `id`; git lists neither the entry nor the readme; `get` by the answered key is refused.

## Reproduction

At `fe981102b` (branch `feat/e4c2-contract-20261120`), in `src/librarian/tools/create_lifecycle_tests.rs`:

```rust
let (_tmp, root) = opted_in(&[("docs/seed.md", "# Seed\n")]);
let nested = root.join("docs/trackers/ledgers");
std::fs::create_dir_all(&nested).unwrap();
git(&nested, &["init", "--quiet"]);
write(&root, README, &ledger());
let ctx = derived_ctx(plain(&root), &[]);
let v = call(&ctx, pick_x(json!({}))).await.unwrap(); // no "id" in v
```

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <probe name> -- --nocapture`.

## Environment

Linux; the unit-test harness (`derived_ctx`, in-memory catalog, opted-in checkout from `derived::testkit::opted_in`). Measured 2026-11-20.

## Root cause

Line numbers at the fix-wave F6 commit (`src/librarian/tools/mod.rs`):

- `written_names` (`:632`) marks the file foreign, so it keeps `id`, only when its path does not start with the session's git root (`:643`, `foreign(!full.starts_with(&project.git_root))`). A file inside a nested repository below the git root starts with it, so it is not foreign: the check compares paths, not the repository that holds the file.
- With `key_is_unique` (the lifecycle entry and collection creates, `src/librarian/tools/create_lifecycle.rs:268` and `:488`), `written_names` asks only `git_ignores(&project.git_root, &own)` (`:660-662`) and drops `id` on `Some(false)`. `git_ignores` (`:685`) calls libgit2's `is_path_ignored`, which reads ignore rules and does not see that git does not descend into a nested repository (its doc comment says so). Measured: `is_path_ignored` gives `Ok(false)` for the entry (probe above).
- `check_key` (`src/librarian/tools/create_lifecycle.rs:174`) lists the checkout's paths, which do not include the nested repository's files, so it refuses no clash either; and `load_collection` reads the folder from disk, so the create succeeds.

The derived index lists files as git does, so it does not hold the new file: measured, `get` by the key is refused.

## Evidence

### The probe output

Quoted under Symptom.

## Hypotheses tried

1. **Hypothesis:** with a nested repository whose directory the checkout also tracks files in, the entry is not listed either. **Test:** first probe: `git init` in `docs/trackers/ledgers/d`, whose readme the checkout tracks. **Verdict:** rejected for that layout: git listed the entry (`listed: true`), so the derived index holds it. **Evidence:** the first probe run, 2026-11-20 (not kept).
2. **Hypothesis:** with an untracked nested repository the entry is not listed and the result drops `id`. **Test:** the probe under Reproduction. **Verdict:** confirmed. **Evidence:** "The probe output".

## Fix

Open. Not fixed in the E4c-2 fix wave, by instruction (file only). A candidate within the no-listing rule: in the `key_is_unique` branch, walk from the parent of the written file up to the git root and keep `id` (`names.unsure()`) when a directory on the way holds a `.git` entry (a few `stat` calls). A submodule needs the same check, since its directory holds a `.git` file.

## Tests added

N/A: not fixed. The probe above is the reproduction.

## Workarounds

None verified for reads. A write by the key still resolves, over the old catalog's row.

## Resume

Add the regression test from Reproduction (assert the result keeps `id`), then the `.git` ancestor walk in the `key_is_unique` branch of `written_names` (`src/librarian/tools/mod.rs`). Measure a submodule the same way.

## References

- Found by the E4c-2 Task 5 review (ledger item r1; the ledger was in the git-ignored SDD workspace, removed after the landing; the facts are restated above).
- The ignored twin, a lifecycle create into a folder git ignores, keeps `id`: `a_lifecycle_create_into_a_folder_git_ignores_keeps_id_and_lists_nothing` (`src/librarian/tools/create_lifecycle_tests.rs`). No test covers a nested repository.

## Triage (2026-12-08)

Reproduced through the current CLI in a disposable Git fixture on 2026-12-08. `doc(create)` returned an entry key and wrote the file in both layouts. The outer Git repository listed the control file and `doc(get)` by key succeeded. With an untracked nested Git repository, the outer Git repository did not list the file and `doc(get)` by the returned key failed. The submodule variant was not tested.

## Candidate fix (2026-12-08)

Candidate `fae6da271` on `fix/nested-lifecycle-create` checks the outer Git listing before lifecycle creation writes a file beneath an embedded repository or gitlink. The refusal names the nested repository and tells the caller to use its workspace or choose a destination in the current checkout. A directory that the outer checkout traverses still produces an entry readable by the returned key.

The regression failed before the change because the embedded-repository create returned success. The candidate passed all 128 selected lifecycle create, scan and path-boundary tests, including embedded repositories, gitlinks with and without a checkout marker, and an outer-tracked control. The rebased fix passed the full gate on `experiments` before the fast-forward, including the regression in both Rust configurations.

## Fix provenance

- **SHA:** `2ad572c5e4020e76f6746f37d29d0e8bcf0ea150` (`experiments`)
- **patch-id:** `91fcdc018f7681178d9bc8f88f4859f65c95988f`
