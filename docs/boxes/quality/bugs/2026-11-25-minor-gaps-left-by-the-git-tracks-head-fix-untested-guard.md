---
kind: entry
status: fixed
title: 'Minor gaps left by the git_tracks HEAD fix: untested guard and path form, signing, name, repeated rev-parse'
closed: 2026-11-28
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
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

## Closed

Fixed in 4b9e942e9 (patch-id 621ce2fbdf72), 95a806200 (patch-id 5087a515506c) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed finding 1 and finding 2 in src/cli/boxes/files.rs. The git_in closure in the_note_of_the_append_judges_an_untracked_or_deleted_gitignore_against_head now passes `-c commit.gpgsign=false -c core.hooksPath=/dev/null`. The unresolved_links doc comment is reflowed to 100 columns. Findings 3 and 4 
