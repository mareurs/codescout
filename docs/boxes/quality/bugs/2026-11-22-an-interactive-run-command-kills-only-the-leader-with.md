---
kind: entry
status: fixed
title: An interactive `run_command` kills only the leader with SIGKILL, and a cancelled call does not stop the child at all
closed: 2026-11-25
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-25 open -> fixed codescout:8fe4d13e-d7a1-48d0-a84e-ff46954307f9'
severity: medium
status_since: 2026-11-25
unverified: 'Read, not run: the interactive path was not exercised (it needs an MCP client with elicitation). Whether the dropped Child is reaped or killed by some other layer was not checked.'
---

## Summary

`run_command(interactive=true)` (`src/tools/run_command/interactive.rs`) ends a child in three places with `child.kill().await`, which sends `SIGKILL` to the leader only. It sets no `kill_on_drop` and has no process-group guard. So an interactive `git commit` that the user cancels while its pre-commit hook runs leaves `.git/index.lock`, the same stale lock as in bug `e1b52000eed05c05`; and a call that is cancelled while it waits for input (`ctx.elicit(...).await?`) returns without stopping the child.

## Symptom (Effect)

Expected, not observed: after an interactive command that runs git is cancelled, `.git/index.lock` remains and every later git write fails. The measurement behind the expectation is in `e1b52000eed05c05` (git 2.56.1: a git killed by `SIGKILL` leaves its lock files, `SIGTERM` does not).

## Reproduction

Not run. Proposed: an MCP client with elicitation, `run_command(command="git commit -m x", interactive=true)` in a repository whose `pre-commit` hook sleeps; answer the elicitation with an empty string; read `.git/` for `index.lock`.

## Environment

`experiments` at `c4743208b` plus the `run_command` fix of `e1b52000eed05c05`; the file was read on 2026-11-19.

## Root cause

- `src/tools/run_command/interactive.rs:161`, `:168`, `:180`: `child.kill().await` is `SIGKILL` to the leader. For `sh -c "git commit ..."` the leader is git itself (the shell execs its last command, measured in `e1b52000eed05c05`), so git dies without cleaning up. A hook it started survives, because nothing signals the group.
- `src/tools/run_command/interactive.rs:80-85`: the child is spawned without `kill_on_drop`, and no `PgidKillGuard` (`src/tools/run_command/inner.rs`) holds it. `ctx.elicit(prompt).await?` at `:156` returns early on an error or a cancelled request, and the dropped `Child` is not killed.

## Evidence

Read, not run: the spawn chain at `:78-85` has no `kill_on_drop`, and the three kill sites. The shared builder `platform::shell_command_configured` puts the child in its own process group (comment at `src/tools/run_command/inner.rs`, Step 5), which is why a group signal would reach the hook.

## Hypotheses tried

N/A.

## Fix

Not started. Reuse what the foreground path now has: a `PgidKillGuard` armed at spawn (`SIGTERM` to the group, `SIGKILL` after `KILL_GRACE`), disarmed when the child has exited, and `terminate_group` in place of the three `child.kill()` calls.

## Tests added

None. The bug is open.

## Workarounds

Do not run `git commit` with `interactive=true`. If the lock is already stale, the check and removal recipe is in the Workarounds section of `e1b52000eed05c05`.

## Resume

Reproduce first (the proposed steps), to settle `unverified`. Then write the red test: an interactive call cancelled during a sleeping hook, asserting no lock file remains (the helpers `repo_with_a_slow_commit` and `git_lock_files` in `src/tools/run_command/tests.rs` fit).

## References

- `docs/issues/archive/2026-11-19-a-run-command-timeout-sigkills-a-git-commit-and-leaves-index-lock-that-blocks-every-later-git-write.md`

## Fix provenance

- **SHA:** `f6e710de35953eded4da9b11530a40d127e6f0c2` (`experiments`)
- **patch-id:** `9dbd1dc7a2c1101048777f88f8cb1465dd69ef91`

## Closed

Fixed by f6e710de3: an interactive call arms a PgidKillGuard after spawn and stop_child ends the whole process group (SIGTERM, then SIGKILL after 2 s) at the four former child.kill() sites; test an_interactive_cancel_leaves_no_descendant_of_the_command_alive (red before, green after). Not covered: cancel during elicitation (guard drop only), Windows build.
