---
kind: entry
status: open
title: box find has no escape for a text that starts with --limit or --meaning, and the commit line of a path with glob characters stages more than its file
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** Two gaps in the input and output of the box verbs.

1. `find` has no escape for a literal text that starts with `--limit` or `--meaning=`: `find -- --limit 3` is refused too, because clap takes the `--`. A search for such a text cannot be made on the CLI.
2. `now`, `edit` and `close` print a commit line for a hand-named entry file whose path has glob characters (`e[x].md`). The line `git add -- <path> && git commit … -- <path>` then also stages the files the glob matches. What would close it: print the "commit by hand" reason when the path contains `*`, `?` or `[`, as `commit_line` (`src/cli/boxes/write.rs`) already does for a line break.

A `:(literal)` pathspec was tried and refused: the stage recorder of this repository compares paths by exact string, so the recorder would not attribute the path. `GIT_LITERAL_PATHSPECS=1` disarms `pre-commit-dead-artifact-ids.sh`.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
