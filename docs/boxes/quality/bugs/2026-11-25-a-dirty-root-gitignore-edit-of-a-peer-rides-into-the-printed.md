---
kind: entry
status: fixed
title: A dirty root .gitignore edit of a peer rides into the printed box-new / hidden-attach commit line
anchors:
- src/cli/boxes/new.rs sha256:ea4a77cfe708053a0b778e9db4e71492732ddef09963f041afff27f2d1d6e8f0
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** When `box new` or the first `--attach --hidden` appends the `.hidden/` line, the printed `git add -- .gitignore && git commit … -- .gitignore` commits the whole file by pathspec. A peer's uncommitted edit of `.gitignore` in the shared checkout rides into that commit without a warning.

**Seen by:** the Task 4 review (experiment B). It matches the existing key-space `also_commit` precedent.

**Fix:** print a one-line warning when `.gitignore` already has uncommitted changes before the append (code in `src/cli/boxes/files.rs` `ensure_hidden_ignored` and the `make_box` note).

## Fix provenance

- **SHA:** `68b5be1f9e7a7cfbd25c471b7bc3197d05194ffc` (`experiments`)
- **patch-id:** `a333f6c1bb03ce2215598ac466c666ad16b3f4f3`

## Closed

Fixed in 68b5be1f9 (patch-id a333f6c1bb03ce2215598ac466c666ad16b3f4f3) with a one-line warning, as the filing proposed. Reproduced on HEAD with the real CLI: `box new worklog` in a repo whose .gitignore held an uncommitted peer line printed a commit line that took it, with no word. The note of the append (box new, the skeleton, `--attach --hidden` on add and edit, text and --json) now ends with "warning: .gitignore also holds changes no commit has ...: read git diff HEAD -- .gitignore first" when the file holds more than HEAD's bytes plus the appended line. The commit line is unchanged: staging only the appended hunk is no safe one-liner, and leaving .gitignore out would leave the .hidden/ line uncommitted. promote and end print the same .gitignore line without the warning; filed separately.
