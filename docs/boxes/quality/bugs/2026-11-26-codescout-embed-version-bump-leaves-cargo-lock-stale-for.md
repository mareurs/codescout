---
kind: entry
status: fixed
title: codescout-embed version bump leaves Cargo.lock stale for locked builds
anchors:
- crates/codescout-embed/Cargo.toml sha256:81ba15c0c15a2bafba8b60b27b7763c01b98a8868b88ae812bed88b3a8d3b711
closed: 2026-11-28
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
---

## Summary

A clean checkout of `experiments` rejects Cargo commands using `--locked` because the workspace member's version and the committed lock entry differ.

## Symptom

`error: cannot update the lock file because --locked was passed to prevent this`

## Reproduction

At `6eabeaab78222ce09838855e6b5439b28ab82f34`, use a fresh linked worktree and run `./scripts/with-slot.sh cargo test --locked --lib prompt`. Cargo exits 101 before compiling. Run `./scripts/with-slot.sh cargo test --offline --lib prompt` in that worktree to allow local lock resolution, then inspect the lockfile difference.

## Root cause

`crates/codescout-embed/Cargo.toml` declares version `0.2.1`. The committed `codescout-embed` package entry in `Cargo.lock` still has `0.2.0`. TOML parsing of both files and the file from `git show HEAD:Cargo.lock` reproduced this mismatch.

## Evidence

The offline retry changed one byte in `Cargo.lock`, at zero-based offset 15864, replacing the final digit in the local `codescout-embed` version. The same byte delta was observed after the two semantic-search prompt pilots.

## Fix

Update the committed lockfile to the workspace member version and run a locked Cargo command in a clean checkout.

## Tests added

None. The locked Cargo invocation reproduces the issue directly.

## Resume

Land the regenerated lockfile as a separate dependency housekeeping change.

## Closed

Fixed in fc9c1c2ef (patch-id 1149fdc27f8b) on experiments, reviewed by an Opus reviewer and green in the gate: Verified at the bytes: Cargo.lock had codescout-embed 0.2.0 while crates/codescout-embed/Cargo.toml has 0.2.1, so `cargo metadata --locked --offline` failed with rc=101 ("cannot update the lock file ... --locked"). I changed that one line in Cargo.lock to 0.2.1. The diff is the single digit and noth
