---
kind: entry
status: in-force
title: git check-ignore -v prints a row for a negated rule, so a row is not a verdict
anchors:
- src/cli/boxes/files.rs sha256:b4cbddf58496984b065ad7463c12df7b1b15592f1f7b0325c671133d28b1f277
created: 2026-11-25
entry_kind: gotcha
log:
- '2026-11-25 new created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-26 new confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-21
---

## What surprises
`git check-ignore -v` prints the matching rule of a path, and a rule that un-ignores (`!keep.log`) is a match too. Code that treats every printed row as "ignored" refuses a file that git would add.

## Way round
Skip a row whose pattern starts with `!`, as `refuse_ignored` in `src/cli/boxes/files.rs` does. For a yes/no answer use `check-ignore -q`, which handles negations. Never read `.gitignore` yourself.

## Reaffirmed

2026-12-21: Checked src/cli/boxes/files.rs: refuse_ignored still skips rows whose pattern starts with '!'; refuse_ignored_passes_a_path_a_negated_rule_unignores is still present.
