---
kind: entry
status: fixed
title: codescout-embed gained public API in 37 commits since v0.15.0 but is still version 0.2.0, so codescout cannot be published against it
closed: 2026-12-20
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-26 open -> landed codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
related:
- '2026-11-23-the-packaged-crate-does-not-compile-18-scripts-files-are'
severity: high
status_since: 2026-12-20
---

**Summary:** `Cargo.toml:68` depends on `codescout-embed = { path = "crates/codescout-embed", version = "0.2.0" }`. A packaged `codescout` replaces the path with the crates.io `codescout-embed` 0.2.0, which lacks API that `codescout` now uses. The in-tree crate still says `version = "0.2.0"`, so `cargo publish -p codescout-embed` (`docs/RELEASE.md:57`, "FIRST, only if it changed") would be refused as an already-uploaded version. Nothing checks this before a release.

**Symptom:** the build of the unpacked crate (reproduction of [[2026-11-23-the-packaged-crate-does-not-compile-18-scripts-files-are]]) also reports 6 errors against the registry crate:

```
error[E0432]: unresolved import `codescout_embed::ceiling`            --> src/retrieval/ceiling.rs:16:22
error[E0425]: cannot find function `split_markdown_with_depth` in module `codescout_embed::chunker` --> src/librarian/catalog/chunk.rs:79:35
error[E0425]: cannot find function `bare_model_name` in crate `codescout_embed`           --> src/retrieval/config.rs:252:49
error[E0425]: cannot find function `normalize_embeddings_base` in crate `codescout_embed` --> src/retrieval/config.rs:681:22
error[E0425]: cannot find value `STATUS_FAILED_MARKER` in crate `codescout_embed`         --> src/tools/semantic/semantic_search.rs:140:46
error[E0425]: cannot find value `CONNECT_FAILED_MARKER` in crate `codescout_embed`        --> src/tools/semantic/semantic_search.rs:211:49
```

**Reproduction:** the steps of the linked entry, at HEAD `9c4c68f08412a9b51adfaee6b21a5939176a4dbf`, then `grep -E '^error\[E04(25|32)\]' <log>`.

**Root cause:** the in-tree crate changed without a version bump. `git rev-list --count v0.15.0..HEAD -- crates/codescout-embed` prints `37`; `ceiling.rs` was added in `49c551d1f` (2026-10-16). `crates/codescout-embed/Cargo.toml` still has `version = "0.2.0"`, the version on crates.io. No test or release step compares the two; `scripts/rb.sh` has no `cargo package` or `cargo publish` step (`grep`).

**Evidence:** `cargo search codescout` lists `codescout-embed = "0.2.0"`. The registry source `~/.cargo/registry/src/*/codescout-embed-0.2.0/src/` has no `ceiling.rs`; the in-tree `crates/codescout-embed/src/` has it.

**Fix:** the bump is done in `3b53ed2e6` (2026-11-25): `codescout-embed` 0.2.1 and `Cargo.toml:68` requires 0.2.1. Checked first: from `v0.15.0` to HEAD the crate removed no public item (`git diff` shows one `-pub` line, `pub use embedder::{Embedder, Embedding}`, which is re-exported again with four more names), so the change is additive. Still open: the durable guard below, and publishing, which stays a release action. Original plan: bump `codescout-embed` (0.2.0 to 0.2.1 if the change is only additive, else 0.3.0) and the requirement in `Cargo.toml:68`, and publish it first at the next release. A durable guard: a release-time check that builds the packaged `codescout` against the published `codescout-embed`, or a test that fails when `crates/codescout-embed` changed since the last tag while its version did not.

**Tests added:** `tests/embed_crate_version.rs` (`eac178f1c`, `experiments`). It asks git for the last `v*` tag, counts commits under `<crate>/src` since it, and compares the version at the tag with the version now, for every publishable crate under `crates/`. Seven controls run the same check on a temporary repository. With the version comparison disabled, `control_a_changed_src_with_the_same_version_is_stale` fails; with the guard in place the real-repository test passes, because `codescout-embed` is 0.2.1. Limit: a change to a test module inside `src/` also asks for a bump. Not checked: that a shallow CI clone skips with a reason instead of failing; the skip prints to stderr.

**Re-checked on HEAD 79e37d6ef (2026-11-26):** `crates/codescout-embed/Cargo.toml:3` and `Cargo.toml:68` both say 0.2.1. `cargo search codescout-embed` still lists 0.2.0, so 0.2.1 is not published. `git rev-list --count v0.15.0..HEAD -- crates/codescout-embed` now prints 39. A grep of `scripts`, `tests` and `docs/RELEASE.md` finds no check that compares the crate version with the last tag. `tests/packaged_includes.rs` covers `include_str!` paths only.

**Resume:** the operator publishes `codescout-embed` 0.2.1 first at the next release (`docs/RELEASE.md:57`); `cargo search codescout-embed` must then list 0.2.1. After that, `close … fixed`.

## Now

Checked 2026-12-11 at `285903ea5`: the crate says 0.2.1, the version guard `tests/embed_crate_version.rs` passes (8 tests), and no `v*` tag after `v0.15.0` exists. The local cargo registry holds only `codescout-embed-0.2.0`; crates.io was not queried. Only the publish at the next release is left.

## Closed

Fixed by 3b53ed2e6 (codescout-embed 0.2.1, crates/codescout-embed/Cargo.toml:3) and eac178f1c: tests/embed_crate_version.rs a_crate_that_changed_since_the_last_tag_has_a_new_version (:144) fails on a revert (tag version 0.2.0 equals the crate version) and control_a_changed_src_with_the_same_version_is_stale (:195) pins the mechanism on a temp repo. Residual: the guard compares only with the last v* tag, so a second API change before the next tag passes; it does not check that 0.2.1 is published; a shallow clone with no tag skips.
