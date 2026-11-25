---
kind: entry
status: fixed
title: A staged-only attached file is labelled committed and unchanged and left out of the git line
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`git_tracks` in src/cli/boxes/files.rs asks `git ls-files`, so a file that is only staged (in the index, not in HEAD) counts as tracked: `add --attach` or `edit --attach` of the same bytes labels it `(committed) (unchanged)` and leaves it out of the git line, though nothing is committed yet.

## Fix
Ask HEAD (`git cat-file -e HEAD:<rel>`) instead of the index; the tests that `git add` to make a file tracked then commit with an inline identity.

## Resume
Test: attach, `git add` the file, attach again; expect the git line.

## Fix provenance

- **SHA:** `255f22cb070ce035b2f4e84ac336d298330bac00` (`experiments`)
- **patch-id:** `984d7887f2aba3f26c2b1607c378d184e8463506`
