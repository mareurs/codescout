---
kind: entry
status: fixed
title: rb.sh names a new untracked crate directory as crates/ and not as its files, and tests/rb-guard.sh has failed on it
anchors:
- scripts/rb.sh sha256:1a2f241e0a9370878ad05b0ed7f15e4272b6e664a104c3adabfee04fff0d7a6d
- tests/rb-guard.sh sha256:164092a3096be5fd2d089f110e299c845b5da5e262661acb6ff1038b74b7ba6f
closed: 2026-12-22
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-21 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-22
---

## Summary

`warn_uncommitted_rust` in `scripts/rb.sh` (line 63) runs `git status --short -- src crates Cargo.toml Cargo.lock`. For an untracked directory git collapses the line to the directory. A new crate `crates/x/lib.rs` therefore shows as `?? crates/`, not as the file.

## Evidence (2026-12-21)

- `tests/rb-guard.sh`: 70 passed, 1 failed: `FAIL a crate source counts` (`expected to find: crates/x/lib.rs`). It was 55 passed, 1 failed on 2026-12-19 before the gate-at-release change: the failure is older than that change.
- A throwaway repo shows it: `git status --short -- crates` prints `?? crates/`; with `--untracked-files=all` it prints `?? crates/x/lib.rs`.

## Consequence

Low. The warning still fires (the path is dirty) and names a directory, not the file. The suite fails on every full run, which hides a later real failure behind a known one.

## Fix direction (not done)

Add `--untracked-files=all` to that `git status` call. The test then passes as written.

## Closed

Fixed in `7b84eb287` (`scripts/rb.sh` uses `--untracked-files=all` in `warn_uncommitted_rust`) and verified on `experiments`: `bash tests/rb-guard.sh` passed 71/71 (`0 failed`), including `a crate source counts`.
