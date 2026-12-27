---
kind: entry
status: inbox
title: 'the door shell-expansion gate refuses intended $VAR expansion and heredocs of other commands: 0 of 109 refusals in 30 days held a live backtick'
created: 2026-12-27
entry_kind: friction
friction_kind: other
log:
- '2026-12-27 inbox created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
session: 24a8005d-a346-457a-8ebf-225b8e3f05c0
severity: med
status_since: 2026-12-27
tool: run_command
---

**What happens:** `run_command` refuses a command that runs `codescout box` or `codescout call` when any unquoted heredoc is in it, or a double-quoted JSON word holds `$`. `door_shell_hazard` (`src/util/path_security.rs`) strips the heredoc bodies first and never looks at them, and it does not check which command the heredoc feeds.

**Measured (3 repositories, 30 days to 2026-12-28, by a script over `usage.db`):** 76 heredoc refusals: 42 feed codescout and expand only variables that the same command sets (`K=…; codescout box … close $K … <<EOF`), often with the backticks already escaped; 28 feed another command (`git commit -F - <<EOF`, `cat > f <<EOF`); 4 hold `$( )`; 2 hold a variable the command does not set. 33 double-quoted JSON refusals: all only `$VAR`. Live backticks: 0 of 109. Eight samples read by hand agree.

**Cost:** one turn each, about 80 sessions.

**Wanted:** judge the body. Refuse a heredoc that feeds the door and holds an unescaped backtick, `$(`, or a `$NAME` the command does not set. The same rule for the double-quoted JSON word. Pass the rest.
