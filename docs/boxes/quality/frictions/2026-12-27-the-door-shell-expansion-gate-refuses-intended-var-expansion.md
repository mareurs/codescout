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

**What happens:** `run_command` refuses a command that runs `codescout box` or `codescout call` when any unquoted heredoc is in it, or a double-quoted JSON word holds `$`. `door_shell_hazard` (`src/util/path_security.rs`) strips the heredoc bodies first and never looks at them.

**Measured (3 repositories, 30 days to 2026-12-28, from `usage.db`, counted again by a second reader):** 109 refusals in about 80 sessions: 76 heredocs, 33 double-quoted JSON words. Live backticks: 0. In 95 (66 and 29) the text expands nothing, or only names that the same command sets (`K=…; codescout box … close $K … <<EOF`). The other 14 hold `$(`, a positional parameter such as `$1`, or a name that the command does not set. No refused text was found that the shell would have damaged.

**Correction (2026-12-28):** the first version said that 28 heredocs feed another command. 8 of those reach the door, through a function, a pipe or a file, so "which command does it feed" is not a safe test.

**Cost:** one turn each; most retries rewrote the text, and at least one dropped the computed commit hash from its note.

**Decision that covers it:** `docs/superpowers/specs/2026-11-21-door-text-fields-raw-design.md` (G4, D5) and D4 of `docs/superpowers/specs/2026-11-21-door-verbs-short-form-design.md` refuse every unquoted heredoc on purpose. A fix amends them, so the operator decides first.

**Proposed:** judge the text. Pass a `$NAME` that the same command sets before it; refuse a live backtick, `$(`, any other name and the special parameters.
