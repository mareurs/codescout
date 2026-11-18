---
id: 50aa63f63e673de7
kind: bug
status: fixed
title: 'BUG: the windows-gnu lib test build and clippy lane fail on unix-only test code in the box commit module and on three cfg-dependent lints'
owners:
- marius
tags:
- cluster/unclassified
closed: 2026-11-18
opened: 2026-11-18
unverified: 'The exit 0 is a local cross-compile from Linux and a Wine run of the filter cli::py:: (34 tests). CI''s windows-gnu steps were not read on a head carrying the fix. The box commit tests that the change gates with cfg(unix) were not run on Windows.'
---

## Summary

At `72cbeae68`, `scripts/build-windows.sh clippy --all-targets -- -D warnings` exits 101 with 7 errors in the lib test target. Six are compile errors (`E0433`, `E0599`) in `src/cli/boxes/commit.rs`, and one is `unused-mut` in `src/librarian/tools/event_create.rs:1353`. Compile errors stop the build before lints run, so they hid two more: `dead_code` for `retrying_on_error` (`src/lsp/client.rs:4283`) and `clippy::useless_vec` (`src/librarian/derived/worktree.rs:790`). A compile error in that target also fails `cargo test --lib` for Windows, so the Wine lib test run could not have built it; that is inferred from the error kind, and the Wine run was not made before the fix.

## Class fit

This is code that only the `cfg(unix)` arms read or compile, written without a `cfg` of its own, so the Windows build sees either a missing item or a definition nothing reads. It is the same family as the two earlier windows-gnu lane bugs listed under References, and it differs in one way: the six compile errors are a hard failure of the test build, not only of a lint.

## Symptom (Effect)

```
error[E0433]: cannot find `unix` in `os`        src/cli/boxes/commit.rs:506, 750, 1352
error[E0599]: no ... `from_mode` found for `Permissions`   src/cli/boxes/commit.rs:811, 882, 1149
error: variable does not need to be mutable     src/librarian/tools/event_create.rs:1353
error: function `retrying_on_error` is never used   src/lsp/client.rs:4283     (after the first fix)
error: useless use of `vec!`                    src/librarian/derived/worktree.rs:790   (after the first fix)
```

The lib target compiles. Only the lib test target fails.

## Reproduction

```bash
scripts/build-windows.sh clippy --all-targets -- -D warnings   # exit 101 at 72cbeae68
```

## Environment

Linux host, `x86_64-pc-windows-gnu` through MinGW, rustc 1.99.1, the script's default feature set. Measured 2026-11-18 on a worktree of `experiments` at `72cbeae68`.

## Root cause

- `src/cli/boxes/commit.rs`: the `tests` module imports `std::os::unix::fs::PermissionsExt` and calls `std::os::unix::fs::symlink` and `Permissions::from_mode`, none of which exist on Windows. The module came with `1ff6f031f` (feat(cli): codescout box commits the new entries of a verb run, by a private index). Which helper holds which call: `hook` (shared by the hook tests) calls `from_mode`; `a_failing_hook_leaves_the_files_and_the_index` and `a_git_that_stops_working_after_the_commit_does_not_read_as_not_committed` call it directly; `a_symbolic_link_is_refused_and_so_is_a_missing_file` and `a_git_component_and_a_symlinked_folder_are_refused` call `symlink`.
- `event_create.rs:1353`: `cases` is mutated only inside a `#[cfg(unix)]` block, so on Windows the `mut` is unused.
- `lsp/client.rs:4283`: `retrying_on_error` is called only by tests that use `LspClient::connect`, which is `#[cfg(unix)]`.
- `derived/worktree.rs:790`: `expected_skips` is pushed to only in a `#[cfg(unix)]` block, so on Windows `vec![]` is a useless allocation.

## Evidence

The four clippy runs on 2026-11-18: 7 errors (the compile errors and `unused-mut`), then 1 (a `from_mode` call in the shared `hook` helper, first gated on the wrong test), then 2 (the two demasked lints), then exit 0 after the fix. The introducing commit for the `commit.rs` module is from `git log -S"std::os::unix::fs::PermissionsExt"`. The origins of the other three were not traced.

## Hypotheses tried

None needed: the compiler names each item.

## Fix

- `commit.rs`: `#[cfg(unix)]` on the `PermissionsExt` import and on four tests (two that call `symlink`, two that call `from_mode` directly); the `set_permissions` call in the shared `hook` helper is `#[cfg(unix)]`, so the tests that use `hook` stay on Windows.
- `event_create.rs`: `#[cfg_attr(not(unix), allow(unused_mut))]` on the `let mut cases`.
- `lsp/client.rs`: `#[cfg(unix)]` on `retrying_on_error`.
- `derived/worktree.rs`: `#[allow(unused_mut, clippy::useless_vec)]` on `expected_skips`.

Measured 2026-11-18: `scripts/build-windows.sh clippy --all-targets -- -D warnings` exits 0; `scripts/build-windows.sh test --lib -- cli::py::` passes 34 of 34; `./scripts/gate.sh --check` passes on every lane on the merged tree (lean 11634, default 11732).

## Fix provenance

- **SHA:** `60cd2553deed23ce55db59bd08319bd10e1c4f18` (`experiments`)
- **patch-id:** `fc1489fb5e9a`

## Tests added

N/A: the regression check is the lane itself. `scripts/build-windows.sh clippy --all-targets -- -D warnings` must exit 0 and `scripts/build-windows.sh test --lib` must build. A unit test cannot observe a `cfg(windows)` compile error from a Linux test run.

## Workarounds

None needed after the fix.

## Resume

None. A test that uses a unix-only call must carry `#[cfg(unix)]` on the test or on the statement, or the Windows lib test build breaks again.

## References

- `docs/issues/2026-11-09-windows-gnu-clippy-red-on-unix-only-items-in-the-native-provenance-fence.md`
- `docs/issues/archive/2026-10-24-the-windows-clippy-lane-fails-on-dead-code-and-an-unused-mut-that-exist-only-on-windows.md`
- `docs/issues/archive/2026-10-23-the-windows-lib-test-build-fails-because-a-mux-test-reads-constants-that-exist-only-on-unix.md`
- `src/cli/boxes/commit.rs`, `src/librarian/tools/event_create.rs`, `src/lsp/client.rs`, `src/librarian/derived/worktree.rs`
