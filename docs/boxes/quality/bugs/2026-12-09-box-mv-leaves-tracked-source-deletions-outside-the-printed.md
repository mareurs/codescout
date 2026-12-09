---
kind: entry
status: fixed
title: box mv leaves tracked source deletions outside the printed staging command
closed: 2026-12-09
created: 2026-12-09
entry_kind: bug
log:
- '2026-12-09 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-09
anchors:
- src/cli/boxes/migrate.rs#commit_line_for sha256:747bf2aceef38fbf487a44a13f89499210e02149c2d5bccee26bfa690b01b934
---

## Summary

The staging command printed by `codescout box mv --apply` omitted the deletions from the old collection and its old box readme. The move was recorded as [[2026-12-09-box-mv-prints-a-commit-line-that-leaves-old-folder-deletions]].

## Reproduction

In a temporary Git repository, commit a box with one collection, then move the collection to a new box with `codescout box mv runtime/recon codescout --apply`. Run the staging half of the printed command. Before the fix, `git diff --cached --no-renames --name-status` showed the new paths and `git diff --name-status` showed the deleted source paths.

The regression test failed with that result against the unchanged renderer at `72f023244`.

## Fix

Use the same pathspecs for the staging scan and the commit. The scan passes each changed, new, or deleted file by name to `git add`. The shared renderer is also used by `box migrate`.

## Tests added

`the_printed_stage_command_includes_the_old_collection_and_box_readme` in `src/cli/boxes/mv.rs` executes the generated staging command and checks the index. The test passes in both Rust configurations of `scripts/gate.sh --check`. A separate CLI run from a subdirectory committed the move and left an unrelated staged file in the index.

## Fix provenance

- **SHA:** 4849ed416d797dfe66bbac8918e7c24e6070516e (experiments)
- **patch-id:** 0956a8338dadf05a3bff9c1b132f4577e1954f00
