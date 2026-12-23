---
kind: entry
status: inbox
title: git worktree add cut by run_command's 30 s default leaves a directory with no .git, and a command run in it silently acts on the main checkout
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:ec143b08-70b0-4153-b695-b2c4f068683d'
session: ec143b08-70b0-4153-b695-b2c4f068683d
severity: low
status_since: 2026-12-23
tool: run_command
---

2026-12-22, load average ~30: `git worktree add --detach .worktrees/gate-run HEAD` passed the 30 s default of run_command and was killed mid-checkout. git removed its `.git/worktrees` entry and left a half-populated `.worktrees/gate-run` with no `.git` and no Cargo.toml. The next call, `cargo test` with cwd there, found the main checkout's Cargo.toml above and built the main checkout with no sign of it. Cost: one job killed, the directory removed by hand, the worktree made again with timeout_secs=240. The timeout hint names run_in_background and a higher timeout_secs; it says nothing about what the killed command left.
