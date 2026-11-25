---
kind: entry
status: fixed
title: The ignore check of a committed attach counts a negated rule as ignoring, so add, edit and promote refuse a file the repository un-ignores
anchors:
- src/cli/boxes/commit.rs sha256:2af0ddf8a35303b87d896937afac3f0b96aae24c6fddd67a9e5f952837b02bf6
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `refuse_ignored` (src/cli/boxes/files.rs) reads `git check-ignore -v` and treats every row as an ignoring rule. `-v` also prints negated matches (pattern starts with `!`) with exit 0. With `.gitignore` = `*.log` plus `!keep.log`, `add --attach keep.log` (and `edit --attach`, and a `promote` that moves such a file) refuses with exit 2 and cites the `!keep.log` rule, although git does not ignore the file. `--hidden` is the workaround.

**Reproduction:** `.gitignore` with `*.log` and `!keep.log`; `codescout box <key> add --title T --attach keep.log`; `git check-ignore -q <dest>` returns 1 (not ignored) while the verb refuses.

**Seen by:** the re-review of the final fix wave of the box-files plan (docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md); the regression came with the F2 fix (commit e001c7d56). No test covers a negation. Code: src/cli/boxes/files.rs `refuse_ignored`.

**Fix:** skip rows whose pattern starts with `!` (or ask `git check-ignore -q` per path and use `-v` only to name the rule); add a test with a negation for add, edit and promote.

## Fix provenance

- **SHA:** `36fa25aecd6102214af48611bbdc905ddf0cc778` (`experiments`)
- **patch-id:** `44c416553e3a4a9473b19751820a259fc668afe9`
