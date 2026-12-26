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
| 2204945 | 2026-12-20 08:21:09 | `codescout start -p <another project>/.worktrees/waits-source/ --locked-project --read-only` |

Their cores are 15.6K, like the other small ones, so there is no stack in them.

What I checked: `find` over `~/work` and `~/agents` for `crash.log` under a `.codescout` directory found three files (codescout, another project, a worktree of that project `fix-project-view-ownerless`). I did not search other roots, and the worktree `waits-source` of pid 2204945 may be deleted, which would remove its `crash.log` with it. The two konsole sessions have no `--project`, so their `crash.log` is under their cwd, which I do not know.

NOT known: whether these three panicked and lost the line (a missing or deleted directory; `sync_append` ignores every error), or aborted without a panic (an explicit abort, a stack overflow, a double panic in the hook).

## Fix and verification

None. From `fd1ae9eac` the hook also appends to the diagnostic log when `--diagnostic` is on, and writes a backtrace, so a repeat is easier to place. A way to settle this one: after the next abort that has no `crash.log` line, read the stderr of the process if its launcher kept it.

## Fix of route (1), 2026-12-21

Merged as 55f12b316 (fix 81f07c53d; not gated, in no release): the panic hook now makes `.codescout/` before it writes `crash.log` (`write_crash_record`, test `a_crash_record_is_written_even_when_the_codescout_directory_does_not_exist`, red then green). Probe on the release binary before the fix: `codescout version > /dev/full` aborts with rc=134; with `.codescout/` in the cwd the line is written, without it nothing is written. That proves the mechanism, not that the three cores of 23:35 and 00:17 (two of them hold 'failed printing to stdout: Broken pipe' in memory) ran in such a directory: the cores are truncated and hold no cwd. The status stays open until a line or a core says which route a later abort took.

## Re-check 2026-12-20: three routes that leave no line

Read at HEAD, not decided per core. (1) The panic hook (`src/logging.rs:232-262`) appends to `crash.log` through `sync_append` (:267-276), which ignores every error and does not create the directory; `logging::init` calls `create_dir_all` only when `debug` is on (:344-346). A `codescout start` with no `.codescout/` under the cwd or `--project` therefore leaves no line, which fits a session started in a fresh worktree. (2) The hook is installed late in `init` (:414). (3) An abort that is not a Rust panic (allocation failure, stack overflow, a C library abort, a panic inside the hook) never reaches the hook; `grep process::abort src` finds none. `fd1ae9eac` adds the thread name, the shutdown state and the stack, not the missing directory. Which core took which route is not decidable by reading; the stderr of the next abort is the next step.

**Census note (from scratch `054d2aa0`, 2026-12-20):** A closed-pipe panic reproduction by a verifier probably left 2 `SIGABRT` cores in `coredumpctl`, which may skew the census count.
