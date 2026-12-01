---
id: df45ce3cd83e2693
kind: bug
status: fixed
title: 'BUG: platform::rename_overwrite has no caller and its docs promise MOVEFILE_REPLACE_EXISTING while the Windows body is remove_file then rename'
owners:
- marius
tags:
- cluster/unclassified
- platform
closed: 2026-11-16
opened: 2026-11-15
severity: low
unverified: 'CLEARED 2026-11-16. Was: whether a script or an external crate calls it. Greps over `src/`, `scripts/`, `tests/` and `crates/` find no use. Other repositories were not searched.'
---

# BUG: platform::rename_overwrite has no caller and its docs promise MOVEFILE_REPLACE_EXISTING while the Windows body is remove_file then rename

## Summary
`crate::platform::rename_overwrite` (`src/platform/mod.rs:124-129`) is documented as "Platform-aware rename that overwrites the destination. On Windows this uses `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`." The Windows body (`src/platform/windows.rs:334-339`) does not call `MoveFileExW`. It calls `remove_file(to)` when `to` exists, then `rename(from, to)`. The Unix body (`src/platform/unix.rs:340-342`) is `std::fs::rename`. No code calls the function: `grep -rn rename_overwrite` over the `*.rs` files finds the three definitions and the wrapper, nothing else.

## Class fit
cluster/unclassified: a doc comment the code contradicts, on a function nothing calls. No existing class names dead code with a false contract.

## Symptom (Effect)
None today, because nothing calls it. A future caller that trusts the doc comment gets, on Windows, a destination that is deleted before the rename. A failure of the rename after the delete leaves neither file at the destination. It is not an atomic replace, and the doc says it is.

## Reproduction
Read path only. `rg rename_overwrite` over `src/` and `tests/`; read the two bodies.

## Environment
Branch `experiments` at `1c6ec18e3`. Found while scouting the no-clobber publish plan (`docs/superpowers/plans/2026-11-15-no-clobber-publish.md`, Finding 3).

## Root cause
The Windows body was written as a portable fallback and the doc comment describes the intended call, not the one made. (inferred from the code, not measured)

## Fix

The function was deleted with its two platform bodies (`src/platform/mod.rs`, `unix.rs`, `windows.rs`), the first option of the earlier text. A grep over `**/*.rs` found no caller, and only archived plans name it. The no-clobber step stays `crate::util::fs::rename_no_clobber`.

## Fix provenance

- **SHA:** `66008e62d` (`experiments`)
- **patch-id:** `37fbd19b1f2a62b6f45599ae1033bc0a0b47e3bf`

## Tests added

N/A: the fix deletes code that nothing calls, so no behaviour changed. Measured 2026-11-16: `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` is clean after the deletion. The Windows body was not compiled here, and it was only a deletion.

## Resume

Fixed by `66008e62d`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References
- `src/platform/mod.rs:124-129`, `src/platform/unix.rs:340`, `src/platform/windows.rs:334`
- `docs/superpowers/plans/2026-11-15-no-clobber-publish.md` (Finding 3)
