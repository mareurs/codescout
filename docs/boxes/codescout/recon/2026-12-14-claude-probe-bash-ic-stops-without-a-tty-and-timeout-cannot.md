---
kind: entry
status: done
title: 'claude-probe: bash -ic stops without a tty, and timeout cannot end it; the probe ran for 30 minutes'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I ran a headless probe through the shell function `claude-albert` with `timeout 300 bash -ic '...'` as a background job. The job showed no output and no end; the wake hook said it was "still running after 30 min". `ps` showed the interactive `bash -ic` in state T (stopped): an interactive shell with no controlling tty is stopped by the kernel. `timeout` signalled its child, but a stopped process does not act on it.

**What I did:** killed my three processes by pid (I had started them). Then ran `bash -c 'eval "$(sed -n 105p ~/.bashrc)"; claude-albert -p ...'` with stdin from `/dev/null`. It ended inside its 140 s timeout and returned the answer.

**Worth keeping:** run a profile's shell function from an agent shell with `bash -c` and the function's line, never with `-i`. When a background job shows no output after the first minutes, look at `ps -o stat` before you wait: T means stopped, not slow.

## Closed

Learned: the rule or the fact is written where the evidence points. Cited by lesson [[2026-12-14-claude-probe-run-a-profile-s-shell-function-with-bash-c]].

Evidence: [[2026-12-14-claude-probe-run-a-profile-s-shell-function-with-bash-c]]
