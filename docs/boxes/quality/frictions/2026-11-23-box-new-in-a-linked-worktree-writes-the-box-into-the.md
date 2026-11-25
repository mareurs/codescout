---
kind: entry
status: inbox
title: box new in a linked worktree writes the box into the worktree, where add refuses and names the main checkout
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
session: 005a8613-5cd2-4c5b-8841-ce5e30f918bb
severity: low
status_since: 2026-11-23
tool: box new
---

**What happened:** In a linked worktree, `codescout box <key> add` is refused with the command to run (`--project <main>`), but `codescout box new <template> <key>` is not refused: it writes docs/trackers/streams/<key>/readme.md into the worktree and prints a plain `git add` line. The box exists only on the worktree branch, and a later `codescout box --project <main> <key> add` finds no such box.

**Measured:** scratch repo with a linked worktree, 2026-11-23. `box new worklog recon2 --title x` from the worktree exited 0 and left an untracked docs/ in the worktree. `box new --project <main> worklog recon ...` from the same worktree wrote the readme in the main checkout and printed `git -C <main> add ...`.

**Wanted:** the same refusal as `add`, naming `codescout box new --project <main> ...`.
