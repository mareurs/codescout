---
kind: entry
status: fixed
title: 'Minors of the fix7 batch: show --json --section, weak tests, box new warning order, move error paths'
closed: 2026-12-11
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: low
status_since: 2026-12-11
---

## Summary
Minors found by the review of the six fix7 commits (6970b3d92, 3d73d214f, b352a844a, 39261602e, 5b3b34138, 8bcd30b29).
- M1 `read.rs:657` `!opts.full` is always true with `--section`; `--json --section` still returns the whole `files` array.
- M2 test `show_of_an_archived_stream_entry_lists_its_files_by_repository_path` (read.rs:2481) passes with or without the removed `/archive` strip.
- M5 `box new` still prints the dirty-.gitignore warning after the commit line (`render_made` new.rs:1189 via `with_notes` read.rs:63-83); attach, promote and the skeleton print it before.
- M6 test `a_crlf_gitignore_that_cannot_be_read_counts_as_other_changes` (files.rs:1649) does not assert that the committed blob holds `\r`; a global text=auto attributes file could send it through the wrong branch.
- M7 `move_entry_files` files.rs:946 `Err(e) => return Err(e)` drops the collected conflicts and names no path; the missing-parent hint test asserts the OS message text (promote.rs:2204).
- M8 the cause assertion in the promote hint test (promote.rs ~2139-2150) passes with the fix reverted (one conflicting file only).
- M9 the entry `box-new-override` was closed fixed, but the symlinked-.gitignore note was not done and its new test pins existing behaviour.

## Fix
- M1 and M7 landed in `a1e9bcba5`. The section view reports the attachment count, and a destination metadata error names the path while keeping the other conflicts.
- M5, M6, M8 and M9 landed in `63851c2ed`. The warning precedes the commit command, the CRLF test checks the committed bytes, the promote test requires both conflicting paths, and an override caused by a symlinked `.gitignore` names the symlink.
- M2 now uses a collection whose real name is `archive`. The archived entry's text and JSON views both assert the repository-relative paths for its committed and hidden attachments.

## Verification
On 2026-12-11, `scripts/mutation-probe.sh` restored the old `/archive` suffix strip in an isolated worktree. The previous regression test passed with that mutation. The revised test failed on the missing attachment list under the same mutation and passed on the current code.

A CLI replay verified the dirty-`.gitignore` warning order, attachment paths and section count. All six targeted tests and `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `a1e9bcba5a738b40e49ed1f656943142f50c8e00` (`experiments`)
- **patch-id:** `d29355e9ad62c5a8f2374f30ada360ba7bd12caa`
- **SHA:** `63851c2ed745a64843fdf13e6e3b7744a1d8f2e1` (`experiments`)
- **patch-id:** `2871dc4e1a4bd9e63c7fab66547031643769f5aa`
- **SHA:** `2c6a93c05d4a406845b0c9211a5fe194c36cb821` (`experiments`)
- **patch-id:** `0cc012e99db11c6aae6e666a739cf1d66df109e2`

## Closed

The CLI and targeted tests verified the previous fixes. The strengthened archive-path test catches the old suffix-strip regression in an isolated mutation run. The full development gate passed.
