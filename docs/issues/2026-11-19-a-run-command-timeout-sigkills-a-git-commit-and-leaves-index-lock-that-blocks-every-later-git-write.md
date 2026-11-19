---
id: e1b52000eed05c05
kind: bug
status: fixed
title: A `run_command` timeout SIGKILLs a `git commit` and leaves `.git/index.lock`, which blocks every later git write
owners:
- marius
tags:
- cluster/unclassified
closed: 2026-11-19
opened: 2026-11-19
severity: high
unverified: 'Windows is not fixed and was not reproduced: the job object (`kill_on_close_job`) is a hard kill, so a killed git there probably leaves the same lock. Not run: a SIGTERM-resistant command in flight while the server exits (the escalation thread dies with the process), and the interactive path.'
---

# BUG: a `run_command` timeout SIGKILLs a `git commit` and leaves `.git/index.lock`, which blocks every later git write

## Summary

`run_command` ends a foreground command that outlives its timeout with `SIGKILL` to the whole process group. When that command is a `git commit` that is still running its pre-commit hooks, git holds `.git/index.lock` and `.git/next-index-<pid>.lock`. `SIGKILL` gives git no chance to remove them. The stale lock then refuses every later git write in the checkout, for every session, until someone deletes it. The operator reports that this has happened before and calls it a serious friction.

## Class fit

Unclassified: the roster `docs/trackers/issue-clusters.md` was not walked for this file, so this is not a claim that no class fits.

## Symptom (Effect)

After a `git commit` run through `run_command` with the default 30 s timeout:

- the tool reports `Command timed out after 30 seconds`;
- the commit is not in `git log`, the paths are still staged;
- `.git/index.lock` exists, and `git add` fails with `fatal: Unable to create '<repo>/.git/index.lock': File exists.`

## Reproduction

Measured 2026-11-19 with git 2.56.1, in a scratch repository (a `pre-commit` hook that runs `sleep 20`, a staged change, then `setsid git commit -q -m slow -- a.txt`; 3 s later the group of THAT process is signalled):

| signal sent to the group | lock files during the hook | after the signal | next `git add` |
|---|---|---|---|
| `SIGKILL` | `index.lock`, `next-index-<pid>.lock` | both remain | `fatal: Unable to create '.../.git/index.lock': File exists.` |
| `SIGTERM` | `index.lock`, `next-index-<pid>.lock` | none | succeeds |

The script signals only `$!` of the commit it started, never a `pgrep` result: a pgrep match could be another session's git process.

## Environment

git 2.56.1, Linux; codescout `experiments` at `c4743208b` (2026-11-19). The default `timeout_secs` of `run_command` is 30.

## Root cause

- `src/tools/run_command/inner.rs:939`: on timeout, `libc::killpg(pgid, libc::SIGKILL)`.
- `src/tools/run_command/inner.rs:42`: `PgidKillGuard::drop` sends the same `SIGKILL` when the call is cancelled.
- git removes its lock files from a signal handler for `SIGTERM` and `SIGINT` (measured above), and cannot do so on `SIGKILL`.

## Evidence

Real incident, 2026-11-19, shared checkout `/home/marius/work/claude/codescout`:

- A `git commit -- <two doc paths>` through `run_command` (default timeout) ended with `Command timed out after 30 seconds`. Its pre-commit hooks (rustfmt check, document-key checks) had been running; the second, identical run took 14 s. Why the first run was slow is not established.
- `.git/index.lock`: 957062 bytes, mtime 10:21:05.33. `.git/next-index-1117789.lock`: 956740 bytes, mtime 10:21:05.39. The timeout fired at 10:21:05.
- No process held either file (a scan of `/proc/*/fd` found none; `pgrep -x git` found none). Pid 1117789 was not running.
- The lock stood about 1.5 minutes until it was removed by hand after those checks. Whether another session's git write failed in that window was not observed.
- Older debris of the same shape sits in the same `.git`: `next-index-1187017.lock` (2026-11-01, 674 KB) and `next-index-9.lock` (2026-09-01, 253 KB). They do not block git (their names carry a pid), but each is a commit that died without cleanup. What killed them is not attributed.

Why it is serious: an agent that meets `index.lock` cannot tell a stale lock from a live peer's lock without the checks above (mtime, size, holder scan). Deleting a live peer's lock can corrupt that peer's commit. Not deleting it blocks all git writes.

## Hypotheses tried

1. The lock is held by a live process. Rejected: no holder (`/proc` scan, `pgrep`).
2. The lock came from a peer session. Rejected: its mtime equals the moment this call timed out, and `next-index-1117789.lock` carries the pid of the killed commit.

## Fix

Built 2026-11-19, candidate 1 (with a correction to the cause):

- The `SIGKILL` that left the lock did not come only from `killpg`. `sh -c "git commit ..."` execs git, so the leader IS git, and tokio's `kill_on_drop(true)` SIGKILLed it before any group signal. Measured: `SIGKILL` to the leader followed by `SIGTERM` to the group still leaves both lock files; `SIGTERM` alone leaves none.
- `src/tools/run_command/inner.rs`: the Unix foreground child is spawned with `kill_on_drop(false)`. `PgidKillGuard`, armed at spawn, calls `terminate_group` when dropped: `SIGTERM` to the whole group, then `SIGKILL` after `KILL_GRACE` (2 s) on a `kill-grace` thread, only if the group is still alive; if the OS refuses the thread it sends `SIGKILL` at once. The guard is not disarmed when the wait failed.
- The timeout arm sends nothing of its own: `.await` consumes the `Timeout`, so the future that holds the guard is dropped before the arm runs. A mutation that removed the arm's old `killpg` survived, and the call was deleted.
- Candidate 2 (a hint after a timed-out git command) and candidate 3 (a longer default timeout for git) were not built.

Not fixed here: Windows (a hard kill through the job object), the interactive path (`0f7b51253e80c221`), and a server that exits inside the grace (a group that ignores `SIGTERM` can outlive it).

## Fix provenance

- **SHA:** `7cfcc0404` (`experiments`)
- **patch-id:** `9803bde563ef`
- **SHA:** `2efe0af87` (`experiments`)
- **patch-id:** `8c27ac3f80bb`
- **SHA:** `9f1e19e65` (`experiments`)
- **patch-id:** `55a978a41be9`

The merge `edc5c91f5` carried them into `experiments`; it is not cited (a merge has no usable patch-id).

## Tests added

`src/tools/run_command/tests.rs`, after `execute_shell_command_timeout_is_enforced`:

- `a_timed_out_git_commit_leaves_no_lock_file` and `a_cancelled_git_commit_leaves_no_lock_file`: a `git commit -- a.txt` with a `pre-commit` hook that sleeps, killed by the timeout and by a dropped call; both assert that no `index.lock` and no `next-index-*.lock` remain, after a control that the hook started. Both failed (lock files left) before the fix.
- `a_command_that_ignores_sigterm_is_still_killed_after_the_grace`: the grace is not a way to survive.
- `a_command_gets_its_grace_to_finish_cleaning_up_after_sigterm`: a handler that needs 1 s finishes (git cleans up in microseconds, so the git tests cannot tell a grace of 2 s from none).

The git fixture shuts the machine's git configuration out (`GIT_CONFIG_GLOBAL=/dev/null`; this machine signs commits). Ten mutations killed (`kill_on_drop(true)` again, `SIGTERM` to `SIGKILL`, no escalation, inverted group-gone test, empty guard drop, grace 0 and 0.5 s). Not covered by a test: the guard staying armed on a failed wait, and the fallback when the OS refuses the thread. Windows: clippy `-D warnings` green; the `run_command` tests need Git Bash and cannot run in the local bare Wine profile.

## Workarounds

Run `git commit` with `run_in_background=true` (the hook wakes the session). If the lock is already stale: check that no process holds it (`find /proc -maxdepth 3 -path '/proc/[0-9]*/fd/*' -lname '*/.git/index.lock'` prints nothing, `pgrep -x git` prints nothing) and that its mtime matches the timeout, then remove `.git/index.lock` and the matching `.git/next-index-<pid>.lock`.

## Resume

N/A. Fixed on Unix. Open follow-ups are separate: the interactive path (`0f7b51253e80c221`); Windows still kills hard through the job object (not reproduced there).

## References

- `docs/conventions/shared-checkout-commit-sequence.md` § 5 (a contended `index.lock` on `git add`).
- `docs/issues/archive/2026-09-25-git-commit-a-sweeps-a-peers-edit-past-both-ownership-guards.md` (how `index.lock` enters a commit, `-a` and `-i`).
