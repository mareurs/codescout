---
kind: entry
status: inbox
title: box close under --project prints a git line without -C <main>, so run from a linked worktree it fails; the worktree refusal prints a literal ellipsis for the rest of the command
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
session: 005a8613-5cd2-4c5b-8841-ce5e30f918bb
severity: low
status_since: 2026-11-23
tool: box close
---

**What happened:** From a linked worktree, `codescout box --project <main> <key> close <entry> done --text reason -` closes the entry in the main checkout and prints `git add -- docs/trackers/.../<entry>.md && git commit -m '...' -- docs/trackers/.../<entry>.md` with no `git -C <main>`. Run in the worktree the line fails (pathspec did not match). `box new --project <main>` prints `git -C <main> add ...` correctly, so the two verbs differ. Also the refusal of `add` and `close` in a worktree prints `codescout box --project <main> <key> add …` with a literal ellipsis, so the agent retypes every flag and the body.

**Measured:** scratch repo with a linked worktree, 2026-11-23, codescout 0.15.0 self-bin.

**Wanted:** every printed git line carries `-C <main>` when `--project` names another checkout; the refusal names the full flags it needs or says that the whole call repeats with `--project <main>` before the key.
