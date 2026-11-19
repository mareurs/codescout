---
id: e1b52000eed05c05
kind: bug
status: open
title: A `run_command` timeout SIGKILLs a `git commit` and leaves `.git/index.lock`, which blocks every later git write
owners:
- marius
tags:
- cluster/unclassified
opened: 2026-11-19
severity: high
unverified: 'Not established: why the first commit ran longer than 30 s (hook time, not measured); what killed the two older next-index-*.lock files (2026-09-01, 2026-11-01); whether the cancel path (PgidKillGuard) leaves the same lock (same signal, not run); behaviour on macOS and Windows (Windows uses a job object, not killpg).'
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

Not started. Candidates:

1. On timeout and on cancel, send `SIGTERM` to the group, wait a short grace (2–5 s), then `SIGKILL`. Measured: `SIGTERM` leaves no lock. Open points: commands that ignore `SIGTERM` pay the grace; `PgidKillGuard::drop` is synchronous, so the delayed `SIGKILL` needs a detached thread or task.
2. After a timeout whose command contained `git`, check for `.git/index.lock` with no holder and an mtime not older than the command start, and say so in the result with the exact removal command. This does not prevent the lock; it only stops the next agent from guessing.
3. Give git write commands a longer default timeout. Weakest: hooks can still outlive any fixed budget.

Candidate 1 is the one that removes the cause; candidate 2 is a safety net for the paths it does not reach.

## Tests added

None. The bug is open.

## Workarounds

Run `git commit` with `run_in_background=true` (the hook wakes the session). If the lock is already stale: check that no process holds it (`find /proc -maxdepth 3 -path '/proc/[0-9]*/fd/*' -lname '*/.git/index.lock'` prints nothing, `pgrep -x git` prints nothing) and that its mtime matches the timeout, then remove `.git/index.lock` and the matching `.git/next-index-<pid>.lock`.

## Resume

Write the red test first: a `run_command` call that runs `git commit` in a scratch repository with a `pre-commit` hook that sleeps, with `timeout_secs=1`; assert that no `index.lock` and no `next-index-*.lock` remains afterwards. It must fail on the current `SIGKILL` path. Then build candidate 1. Also run the cancel path (`PgidKillGuard`, an Escape during a commit): it sends the same signal but was not run.

## References

- `docs/conventions/shared-checkout-commit-sequence.md` § 5 (a contended `index.lock` on `git add`).
- `docs/issues/archive/2026-09-25-git-commit-a-sweeps-a-peers-edit-past-both-ownership-guards.md` (how `index.lock` enters a commit, `-a` and `-i`).
