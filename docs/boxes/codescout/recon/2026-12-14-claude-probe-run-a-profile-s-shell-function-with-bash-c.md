---
kind: entry
status: open
title: 'claude-probe: run a profile''s shell function with bash -c, never bash -i, and look at ps stat when a job is silent'
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Rule:** from an agent shell, run a profile's function (`claude-albert` and its siblings) as `bash -c 'eval "$(sed -n <line> ~/.bashrc)"; <function> -p ...' < /dev/null`. Never use `bash -i`. When a background job prints nothing after the first minutes, run `ps -o pid,stat,cmd` first: state T means stopped, and waiting does not help.

**Applies when:** you start a headless `claude -p` through a shell function, or any job through an interactive shell, from a session with no tty.

**Because:** [[2026-12-14-claude-probe-bash-ic-stops-without-a-tty-and-timeout-cannot]]
