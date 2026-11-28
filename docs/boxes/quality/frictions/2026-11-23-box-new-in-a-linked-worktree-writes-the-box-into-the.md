---
kind: entry
status: wontfix
title: box new in a linked worktree writes the box into the worktree, where add refuses and names the main checkout
closed: 2026-11-28
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 005a8613-5cd2-4c5b-8841-ce5e30f918bb
severity: low
status_since: 2026-11-28
tool: box new
---

**What happened:** In a linked worktree, `codescout box <key> add` is refused with the command to run (`--project <main>`), but `codescout box new <template> <key>` is not refused: it writes docs/trackers/streams/<key>/readme.md into the worktree and prints a plain `git add` line. The box exists only on the worktree branch, and a later `codescout box --project <main> <key> add` finds no such box.

**Measured:** scratch repo with a linked worktree, 2026-11-23. `box new worklog recon2 --title x` from the worktree exited 0 and left an untracked docs/ in the worktree. `box new --project <main> worklog recon ...` from the same worktree wrote the readme in the main checkout and printed `git -C <main> add ...`.

**Wanted:** the same refusal as `add`, naming `codescout box new --project <main> ...`.

## Closed

The premise that `add` refuses in a linked worktree is gone. Since E6a-R7 a linked worktree writes its own files (card text src/cli/boxes/core.rs:158; tests in src/cli/boxes/write.rs), so `box new` writing into the worktree is consistent.
