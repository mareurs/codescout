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
2. Done in c7ed6a3a0 (patch-id e741889554ba02e617a3ca39315734b395dd84e7): `commit_line` (`src/cli/boxes/record.rs`) gives no line for a path with `*`, `?`, `[` or a backslash, and says to commit by hand. Measured with git 2026-11-23: `git add -- 'e[x].md'` stages `ex.md` too, and `git add -- 'a\b.md'` stages `ab.md`. Only gap 1 is open.

A `:(literal)` pathspec was tried and refused: the stage recorder of this repository compares paths by exact string, so the recorder would not attribute the path. `GIT_LITERAL_PATHSPECS=1` disarms `pre-commit-dead-artifact-ids.sh`.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
