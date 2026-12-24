---
kind: entry
status: fixed-verified
title: git worktree add cut by run_command's 30 s default leaves a directory with no .git, and a command run in it silently acts on the main checkout
closed: 2026-12-24
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:ec143b08-70b0-4153-b695-b2c4f068683d'
- '2026-12-24 inbox -> fixed-verified codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
session: ec143b08-70b0-4153-b695-b2c4f068683d
severity: low
status_since: 2026-12-24
tool: run_command
---

2026-12-22, load average ~30: `git worktree add --detach .worktrees/gate-run HEAD` passed the 30 s default of run_command and was killed mid-checkout. git removed its `.git/worktrees` entry and left a half-populated `.worktrees/gate-run` with no `.git` and no Cargo.toml. The next call, `cargo test` with cwd there, found the main checkout's Cargo.toml above and built the main checkout with no sign of it. Cost: one job killed, the directory removed by hand, the worktree made again with timeout_secs=240. The timeout hint names run_in_background and a higher timeout_secs; it says nothing about what the killed command left.

## Closed

Fixed in 57d8ee798 (experiments). Cause, reproduced with git 2.56.1: on SIGTERM git deletes the folder it was filling, and the SIGKILL 2 s later cut that deletion. A `git worktree add` now gets 60 s; with the whole group stopped by SIGTERM alone, 40 of 40 cuts left no folder (the branch of `-b` stays in 38, and the timeout hint says so). `run_command` refuses a command whose `cwd` or opening `cd` is a half-made worktree, unless `acknowledge_risk`. 1163 tests of `run_command` and `util` pass, clippy is clean, and 12 of 12 mutants fail a test. Not covered: interactive mode, the file tools, a `cd` to a path held in a variable.
