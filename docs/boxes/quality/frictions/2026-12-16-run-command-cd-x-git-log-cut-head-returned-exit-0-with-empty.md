---
kind: entry
status: inbox
title: 'run_command: ''cd X && git log ... | cut | head'' returned exit 0 with empty stdout'
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-16
tool: run_command
---

No detail given.

Not reproduced 2026-12-20 (HEAD `e2068db13`, installed build `87eabbbfa`): `cd /home/marius/work/claude/codescout && git log --oneline | cut -c1-40 | head -3` returned three lines, and the same command with `-n 3 --format='%h %s' | cut -c1-30 | head -2` returned two lines with `exit=0`. One side effect, seen only in the first call: the answer carried `unfiltered_output_lines: 16934`, the whole history in a buffer, although `head -3` cut the shown text to three lines. To reopen: file the exact command and its working directory from the call that returned empty stdout.
