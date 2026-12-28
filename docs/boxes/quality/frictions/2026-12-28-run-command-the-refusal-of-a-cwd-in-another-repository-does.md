---
kind: entry
status: fixed-verified
title: 'run_command: the refusal of a cwd in another repository does not name workspace='
closed: 2026-12-28
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 inbox -> fixing codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 fixing -> fixed-verified codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
session: 24a8005d-a346-457a-8ebf-225b8e3f05c0
severity: low
status_since: 2026-12-28
tool: run_command
---

**What happens:** `run_command(command, cwd="<path in another repository>")` answers "escapes project root" with a hint that only asks for a subdirectory of the project. The agent wants to run the command there, and `workspace="<repository top>"` does exactly that, but the refusal does not say it. The agent pays one or more extra calls.

**Seen:** 53 refusals since 2026-11-28 in the usage databases of 3 repositories. Those that were read nearly all name another repository.

**Wanted:** the refusal names the call that works: `workspace="<top>"`, with `cwd="<rest>"` for a folder below it, and `cd <path> &&` for a folder outside every repository. A server started with `--locked-project` keeps the old text.

**Fix:** `d061c1f4f`, and `43a15736a` for a repository whose top is the home folder or above it (it gets the `cd` form). Merged into `experiments` as `fa45711ef` on 2026-12-28. Not installed. To close: a replay on an installed build that holds the fix.

## Closed

Replayed on 2026-12-29 through the MCP server of the installed build `68421008c` (rows in `usage.db`, 2026-12-28 22:06:04 and 22:06:05 UTC).

- `run_command(command="pwd", cwd="<another repository>/src")`: the hint is `Run it there: pass workspace="<that repository>" and cwd="src".`; the same command sent that way printed the folder.
- `run_command(command="pwd", cwd="/usr/share")`: the hint is "Start the command with `cd /usr/share &&` and pass no cwd."
