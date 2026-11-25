---
kind: entry
status: new
title: git check-ignore -v prints a row for a negated rule, so a row is not a verdict
anchors:
- src/cli/boxes/files.rs sha256:fb43910cb84f3b9cdf5261d898b9192a6aee2fed8cf931b6ca56dda5c7e33582
created: 2026-11-25
entry_kind: gotcha
log:
- '2026-11-25 new created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## What surprises
`git check-ignore -v` prints the matching rule of a path, and a rule that un-ignores (`!keep.log`) is a match too. Code that treats every printed row as "ignored" refuses a file that git would add.

## Way round
Skip a row whose pattern starts with `!`, as `refuse_ignored` in `src/cli/boxes/files.rs` does. For a yes/no answer use `check-ignore -q`, which handles negations. Never read `.gitignore` yourself.
