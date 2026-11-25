---
kind: entry
status: open
title: A dirty root .gitignore edit of a peer rides into the printed box-new / hidden-attach commit line
anchors:
- src/cli/boxes/new.rs sha256:ea4a77cfe708053a0b778e9db4e71492732ddef09963f041afff27f2d1d6e8f0
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** When `box new` or the first `--attach --hidden` appends the `.hidden/` line, the printed `git add -- .gitignore && git commit … -- .gitignore` commits the whole file by pathspec. A peer's uncommitted edit of `.gitignore` in the shared checkout rides into that commit without a warning.

**Seen by:** the Task 4 review (experiment B). It matches the existing key-space `also_commit` precedent.

**Fix:** print a one-line warning when `.gitignore` already has uncommitted changes before the append (code in `src/cli/boxes/files.rs` `ensure_hidden_ignored` and the `make_box` note).
