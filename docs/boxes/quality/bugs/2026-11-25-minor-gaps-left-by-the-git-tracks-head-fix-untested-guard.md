---
kind: entry
status: open
title: 'Minor gaps left by the git_tracks HEAD fix: untested guard and path form, signing, name, repeated rev-parse'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
Minors of the review of 255f22cb0 (src/cli/boxes/files.rs):
- m2 no test covers the `rev-parse --git-dir` guard in `git_tracks`; deleting it keeps every test green.
- m3 no test tells `HEAD:./<rel>` from `HEAD:<rel>`; every test root is the repo top.
- m4 other test helpers (`commit_gitignore`, the test near the gitignore-against-head note) commit without disabling signing; global commit.gpgsign is true on this machine.
- m5 the name `git_tracks` misdescribes the check: HEAD holds the path and the working copy equals HEAD.
- m6 `rev-parse --git-dir` runs once per attached file; it could run once per `plan_attach` call.

## Fix
Add the two tests, disable signing in the helpers, rename (e.g. `head_holds_unchanged`), hoist the repo check.
