---
kind: entry
status: in-force
title: git check-ignore -v prints a row for a negated rule, so a row is not a verdict
anchors:
- src/cli/boxes/files.rs sha256:35803ad3c300482123c45ea5408403582b653da583377a6e3882dca8b4f223a1
created: 2026-11-25
entry_kind: gotcha
log:
- '2026-11-25 new created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-26 new confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-20
---

## What surprises
`git check-ignore -v` prints the matching rule of a path, and a rule that un-ignores (`!keep.log`) is a match too. Code that treats every printed row as "ignored" refuses a file that git would add.

## Way round
Skip a row whose pattern starts with `!`, as `refuse_ignored` in `src/cli/boxes/files.rs` does. For a yes/no answer use `check-ignore -q`, which handles negations. Never read `.gitignore` yourself.
