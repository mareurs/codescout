---
kind: entry
status: recorded
title: 'T-34: a chained `run_command` reports the ECHO''s exit code, not the command''s'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-34
**Tool:** run_command
**Verdict:** legitimate
**Session:** cda3afe5 (codescout self, 2026-09-06)
**Summary:** `run_command("cargo test …; echo \"LANE exit=$?\"")` returns the ECHO's status in the envelope, so the response reads `exit_code: 0` while cargo exited `101`. The `$?` inside the echo captures cargo's status correctly and prints it to STDOUT — so the truth is in stdout and a zero is in the envelope, with nothing marking the disagreement. `passed: 0` in the same response compounds it: that reads as "no tests matched the filter" rather than "nothing compiled" — a plausible value where an error belongs. Hit twice in one evening by peer `codescout-3d` (`ba061586`) and reported here. The filing session had used the identical chained form for EVERY four-command gate run that day and read the right number only because it greps the echoed `LANE exit=` marker out of stdout rather than reading `exit_code` — habit, not design, and one attention lapse from the same failure, which is why it is filed even though it never actually misled that session.
**Prompt gap:** `CLAUDE.md` § *Development Commands* says *"Read the exit codes instead"* — that is about `;` vs `&&` and which STEP may be short-circuited, not about WHICH COMMAND's code the envelope reports. No surface states that a chained `run_command`'s `exit_code` is the last command's, so the trailing `echo` the gate's own form encourages (to label each lane) makes the envelope unconditionally `0`. The working practice — echo a labelled exit per lane, then grep the marker instead of reading `exit_code` — is undocumented. Two candidate fixes: `run_command` reports the highest non-zero exit in a chain, or the gate's documented form carries the marker-read instruction with it.

### T-34 — a chained `run_command` reports the ECHO's exit code, not the command's
**Session:** cda3afe5 (codescout self, 2026-09-06)

`run_command("cargo test …; echo \"LANE exit=$?\"")` returns the **echo's** status in the
envelope, so the response reads `exit_code: 0` while cargo exited `101`. The `$?` inside the
echo captures cargo's status correctly and prints it to **stdout** — so the truth is in stdout
and a zero is in the envelope, disagreeing with nothing to mark it. `passed: 0` in the same
response compounds it: that reads as *"no tests matched the filter"* rather than *"nothing
compiled"* — a plausible value where an error belongs.

Hit twice in one evening by peer `codescout-3d` (`ba061586`) and reported here. This session had
used the identical chained form for **every** four-command gate run that day and read the right
number only because it greps the echoed `LANE exit=` marker out of stdout rather than reading
`exit_code`. That is habit, not design, and one attention lapse from the same failure — which is
why this is filed even though it never actually misled this session.

**Verdict:** legitimate — deliberately. The call is the gate's own documented form and the chain
is correct; the defect is in what the envelope reports about it. Filing it as `wrong-tool` would
aim the remedy at the caller, and there is nothing for a caller to do differently except
distrust a field.
**Prompt gap:** `CLAUDE.md` § *Development Commands* says *"Read the exit codes instead"* — that
is about `;` vs `&&` and which STEP may be short-circuited, not about **which command's** code the
envelope reports. No surface states that a chained `run_command`'s `exit_code` is the last
command's, so the trailing `echo` the gate's own form encourages (to label each lane) makes the
envelope unconditionally `0`. The working practice — echo a labelled exit per lane, then grep the
marker instead of reading `exit_code` — is undocumented. Two candidate fixes: `run_command`
reports the highest non-zero exit in a chain, or the gate's documented form carries the
marker-read instruction with it.
