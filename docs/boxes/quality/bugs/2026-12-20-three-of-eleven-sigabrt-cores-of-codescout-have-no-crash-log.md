---
kind: entry
status: open
title: Three of eleven SIGABRT cores of codescout have no crash.log line, so their cause is unknown
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
severity: low
status_since: 2026-12-20
unverified: 'true'
anchors:
- src/logging.rs sha256:1b81b22c59acc8e9f110d0f8b6147eab7d8e1644afdcfceb1cc2b92ac7057087
---

## Reproduction

`coredumpctl list` on 2026-12-20 held 11 `SIGABRT` cores of `codescout` (2026-12-19 22:23 to 2026-12-20 19:44). Eight match a `.codescout/crash.log` line by epoch (the epoch is in the core file name). Three do not:

| pid | time (EET) | command line |
|---|---|---|
| 273682 | 2026-12-20 01:09:38 | `/home/marius/.cargo/bin/codescout start` (konsole scope) |
| 1702503 | 2026-12-20 01:51:54 | `/home/marius/.cargo/bin/codescout start` (konsole scope) |
| 2204945 | 2026-12-20 08:21:09 | `codescout start -p /home/marius/work/claude/overseer/.worktrees/waits-source/ --locked-project --read-only` |

Their cores are 15.6K, like the other small ones, so there is no stack in them.

What I checked: `find` over `~/work` and `~/agents` for `crash.log` under a `.codescout` directory found three files (codescout, overseer, overseer worktree `fix-project-view-ownerless`). I did not search other roots, and the worktree `waits-source` of pid 2204945 may be deleted, which would remove its `crash.log` with it. The two konsole sessions have no `--project`, so their `crash.log` is under their cwd, which I do not know.

NOT known: whether these three panicked and lost the line (a missing or deleted directory; `sync_append` ignores every error), or aborted without a panic (an explicit abort, a stack overflow, a double panic in the hook).

## Fix and verification

None. From `fd1ae9eac` the hook also appends to the diagnostic log when `--diagnostic` is on, and writes a backtrace, so a repeat is easier to place. A way to settle this one: after the next abort that has no `crash.log` line, read the stderr of the process if its launcher kept it.
