---
kind: entry
status: fixed-verified
title: 'the door shell-expansion gate refuses intended $VAR expansion and heredocs of other commands: 0 of 109 refusals in 30 days held a live backtick'
closed: 2026-12-28
created: 2026-12-27
entry_kind: friction
friction_kind: other
log:
- '2026-12-27 inbox created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 inbox -> fixing codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 fixing -> fixed-verified codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
session: 24a8005d-a346-457a-8ebf-225b8e3f05c0
severity: med
status_since: 2026-12-28
tool: run_command
---

**What happens:** `run_command` refuses a command that runs `codescout box` or `codescout call` when any unquoted heredoc is in it, or a double-quoted JSON word holds `$`. `door_shell_hazard` (`src/util/path_security.rs`) strips the heredoc bodies first and never looks at them.

**Measured (3 repositories, 30 days to 2026-12-28, from `usage.db`, counted again by a second reader):** 109 refusals in about 80 sessions: 76 heredocs, 33 double-quoted JSON words. Live backticks: 0. In 95 (66 and 29) the text expands nothing, or only names that the same command sets (`K=…; codescout box … close $K … <<EOF`). The other 14 hold `$(`, a positional parameter such as `$1`, or a name that the command does not set. No refused text was found that the shell would have damaged.

**Correction (2026-12-28):** the first version said that 28 heredocs feed another command. 8 of those reach the door, through a function, a pipe or a file, so "which command does it feed" is not a safe test.

**Cost:** one turn each; most retries rewrote the text, and at least one dropped the computed commit hash from its note.

**Decision that covers it:** `docs/superpowers/specs/2026-11-21-door-text-fields-raw-design.md` (G4, D5) and D4 of `docs/superpowers/specs/2026-11-21-door-verbs-short-form-design.md` refuse every unquoted heredoc on purpose. A fix amends them, so the operator decides first.

**Fix, merged into `experiments` on 2026-12-28 (`0c6215ec1`, `c7f9fdc49`), installed the same day:** the old gate stays as it is. A command that it refuses is exempt when, from the first unquoted heredoc, `"{` or `--body "` to the end of the command, the shell expands nothing but `$NAME` or `${NAME}` of a name that the command sets before that point (`door_tail_live_text` in `src/util/path_security.rs`). The refusal now shows the live text and says how to expand on purpose. The two designs are amended. The twin guard of the companion plugin has the same rule (claude-plugins `285ede1b`, `805b3538`).

**Effect:** 68 of the 109 refused commands pass. The other 41 stay refused; 14 of them hold a real `$(`, a positional parameter or a name from outside, and 27 are fine but have a later `$(…)`, a later backtick, or a name set too late.

**Why not wider:** a first rule judged each heredoc body and would pass 95, but it had to read heredocs as bash does. Two implementers and a review found more than ten commands in which it passed a live backtick.

**Close when:** a replay on the installed binary passes an unquoted heredoc with a set name and refuses one with a backtick.

## Closed

Verified on the installed binary `4f48d1c84`, 2026-12-28, through `run_command`. An unquoted heredoc whose body is only `$V`, set at the start of the command, was refused by the binary before it (`e53ec9d99`) and now runs. The same form with a live backtick in the body is refused, and the hint says how to expand on purpose and shows the live text. The full gate was green on this commit. The field count of the next weeks is not measured.
