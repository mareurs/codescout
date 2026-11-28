---
id: e0a1ec8d7f0e76f9
kind: bug
status: wontfix
title: 'BUG: librarian import_codescout checks that workspace.toml is absent and then writes it with a truncating std::fs::write'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-15
severity: low
unverified: 'CLEARED 2026-11-16. Was: the path is CLI only. It is not: `import_codescout` is cfg(test) and has one test caller.'
---

# BUG: librarian import_codescout checks that workspace.toml is absent and then writes it with a truncating std::fs::write

## Summary
`import_codescout` (`src/librarian/mod.rs`, the CLI import of a codescout registry) refuses when `ws_path.exists()` (`src/librarian/mod.rs:499`) and later writes the serialised workspace with `std::fs::write(ws_path, &toml_str)` (`src/librarian/mod.rs:597`). The two calls are separate, so a `workspace.toml` that appears between them is truncated and replaced. The write also truncates before it writes, so a failed write leaves a short or empty file. `exists()` follows a link and answers false for a dangling one, so the write goes through such a link and creates its target.

## Class fit
cluster/unclassified: the same check-then-write shape as the `create_file`, `doc(move)` and `doc(create)` bugs fixed or filed on 2026-11-14, on a CLI-only path. No existing class names a path replacement that follows a separate existence check.

## Symptom (Effect)
Two imports run together, or an import runs while a person writes `workspace.toml`. Both pass the check at `:499`. The second write replaces the first file, and both callers print `imported N roots`. The refusal "workspace.toml already exists ... Merge manually." exists to stop this loss, and it does not hold in the window.

## Reproduction
Read path only: `import_codescout` -> `ws_path.exists()` (L499) -> read of the registry and the build of roots and rules -> `create_dir_all` -> `std::fs::write` (L597). The build between the check and the write widens the window.

## Environment
Branch `experiments` at `1c6ec18e3`. Found by the whole-branch review of the no-clobber publish plan (`docs/superpowers/plans/2026-11-15-no-clobber-publish.md`).

## Root cause
The check and the write are two calls and the write replaces by design. The helper that closes this exists now: `crate::util::fs::write_new_utf8`, which publishes with a hard link and fails with `AlreadyExists` when anything is at the path. (inferred from the code, not measured)

## Fix

Not fixed, on purpose. Read 2026-11-16 at the bytes: `import_codescout` (`src/librarian/mod.rs:566-567`) carries `#[cfg(test)]`, so it does not exist in a normal build. A grep over `src/` finds one caller, the test `imports_codescout_projects` in the same file, and no hit in `scripts/`. The "CLI only" statement in this file's earlier text was wrong. No production path reaches the check and the write, so the race has no victim. A fix would be `write_new_utf8(ws_path, &toml_str)` with the same "already exists ... Merge manually." refusal on `AlreadyExists`. It would guard test-only code, so it was not made. If the function ever leaves `cfg(test)`, reopen this bug and apply that fix then.

## Tests added

N/A: not fixed, because the code is test-only. See Fix.

## Resume

Closed as `wontfix` on 2026-11-16. The function is `#[cfg(test)]` only. Reopen it if the function moves into a normal build.

## References
- `src/librarian/mod.rs:499`, `src/librarian/mod.rs:597`
- `src/util/fs.rs` (`write_new_utf8`, `set_before_publish`)
- a2baa3ad8e32cff9 (the `create_file` sibling), [[2026-11-14-doc-move-renames-over-a-destination-that-appears-after-the-exists-check]] (the `doc(move)` sibling), [[2026-11-14-doc-create-plain-fs-write-after-exists-check-overwrites-a-document-that-appears-between]] (the `doc(create)` sibling)
