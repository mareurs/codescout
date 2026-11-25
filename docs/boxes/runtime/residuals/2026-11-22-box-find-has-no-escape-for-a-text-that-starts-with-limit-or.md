---
kind: entry
status: done
title: box find has no escape for a text that starts with --limit or --meaning, and the commit line of a path with glob characters stages more than its file
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-23
---

**Open.** Two gaps in the input and output of the box verbs.

1. `find` has no escape for a literal text that starts with `--limit` or `--meaning=`: `find -- --limit 3` is refused too, because clap takes the `--`. A search for such a text cannot be made on the CLI.
2. Done in c7ed6a3a0 (patch-id e741889554ba02e617a3ca39315734b395dd84e7): `commit_line` (`src/cli/boxes/record.rs`) gives no line for a path with `*`, `?`, `[` or a backslash, and says to commit by hand. Measured with git 2026-11-23: `git add -- 'e[x].md'` stages `ex.md` too, and `git add -- 'a\b.md'` stages `ab.md`. Only gap 1 is open.

A `:(literal)` pathspec was tried and refused: the stage recorder of this repository compares paths by exact string, so the recorder would not attribute the path. `GIT_LITERAL_PATHSPECS=1` disarms `pre-commit-dead-artifact-ids.sh`.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Closed

Both gaps are closed. Gap 2 (glob characters in a commit line): c7ed6a3a0, patch-id e741889554ba02e617a3ca39315734b395dd84e7. Gap 1 (no escape for a text that starts with `--limit` or `--meaning=`): e952f169c, patch-id 20c9434dc95c5fdcf3679679ac0fd86c418ebfa1 (git patch-id --stable).

Gap 1 was not a missing escape. The check refuses an argument that equals `--limit` or starts with `--limit=` or `--meaning=`, so a text that starts with a space is searched: measured 2026-11-23, `find " --limit"` finds this entry. What was missing was the way out in the refusal text, and the doc comment of `find_args` said no way existed. The refusal now says "to look for that text itself, start it with a space", and the comment is corrected. No new flag and no second spelling: a rare need gets one sentence in the refusal, not a new surface.

Checked on a clean worktree (HEAD plus this diff): `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` exit 0, `cli::boxes` 650 passed, including the extended test (the refusal carries the way out; `" --limit"`, `" --meaning=retries"` and `" --limit=3"` are searched). The full gate of the shared tree was red from other sessions' uncommitted work: a `file_decision` signature change in decisions.rs, door.rs, write.rs and boxes.rs (lean and clippy do not compile; one default test in write.rs) and two tracker-conventions guide tests in the Python lane. None is in read.rs. Not run: the lean lane on the clean worktree.
