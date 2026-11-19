---
id: effc030a49055443
kind: bug
status: taken
title: 'BUG: a key_gate test writes a non-UTF-8 file name and is not ignored on macOS'
tags:
- cluster/repro-env-diverges-from-gate-env
claimed_at: 2026-11-19
claimed_by: 4bbde027-1431-49b4-b1f0-30a54064c53c
opened: 2026-11-19
owner: marius
severity: low
unverified: 'Not run on macOS: the failure is inferred from the test body and from the repository''s record of the same class; no macOS run has shown it.'
---

# BUG: a key_gate test writes a non-UTF-8 file name and is not ignored on macOS

## Summary
`a_non_utf8_path_is_skipped_and_counted_not_fatal` in `src/cli/key_gate.rs` (the test starts at about line 985) creates the file `b/caf\xe9.md` with `std::fs::write(...).unwrap()`. It is gated only by `#[cfg(unix)]`. The macOS file system (APFS) refuses a non-UTF-8 name, so the `unwrap()` panics there. The test has not been run on macOS.

## Class fit
The test passes on the Linux gate and, by the repository's own record, a test of this form fails on the macOS CI lane. The environment where it was written and run differs from the environment CI runs it in, which is the trait of this class. It differs from the class's other members because the divergence is the file system's name rules, not a variable or a tool version.

## Symptom (Effect)
Expected on macOS: a panic at the `std::fs::write` call, with the error `EILSEQ` (illegal byte sequence). Not observed; see Environment.

## Reproduction
Not run. On a macOS host: `cargo test -p codescout --lib -- key_gate::tests::a_non_utf8_path_is_skipped_and_counted_not_fatal`.

## Environment
Found by reading, 2026-11-19, by a whole-branch reviewer of the box minors wave, who noted that `.github/workflows/ci.yml` runs `test` on `macos-latest` for every push to `experiments`. The house convention for this class is `src/librarian/lifecycle/scan.rs:587-590` (`#[cfg_attr(target_os = "macos", ignore = "APFS refuses a non-UTF-8 file name (EILSEQ); see FS_KEEPS_NON_UTF8_NAMES")]`). The record of the earlier fix is `docs/issues/2026-11-01-macos-ci-fixtures-are-spelled-through-the-var-symlink.md`.

## Root cause
Unconfirmed. The test body (read 2026-11-19) writes the name with `std::fs::create_dir_all` and `std::fs::write` and has no `ignore` for macOS.

## Evidence
- `src/cli/key_gate.rs`, the test body shown above, with `#[cfg(unix)]` and no `cfg_attr(target_os = "macos", ignore ...)`.
- The reviewer's finding: the same pattern in the box minors wave was fixed with the `scan.rs` convention before merge (commit `d70b061b6`).

## Hypotheses tried
None.

## Fix
Add the `cfg_attr` ignore of the house form to this test, or build the name without touching the file system.

## Tests added
N/A: not fixed.

## Workarounds
None needed on Linux.

## Resume
Confirm on a macOS host or in the CI lane, then apply the ignore.

## References
- `src/cli/key_gate.rs` (the test above)
- `src/librarian/lifecycle/scan.rs:587-590`
- `docs/issues/2026-11-01-macos-ci-fixtures-are-spelled-through-the-var-symlink.md`
