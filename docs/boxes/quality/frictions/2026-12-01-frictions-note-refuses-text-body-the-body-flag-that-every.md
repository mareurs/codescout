---
kind: entry
status: duplicate
title: frictions note refuses --text body -, the body flag that every other box verb takes
closed: 2026-12-01
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-01 inbox -> duplicate codescout:648b7f33-a105-4903-aafc-63966f8241ed'
session: 648b7f33-a105-4903-aafc-63966f8241ed
severity: low
status_since: 2026-12-01
tool: codescout box
---

**What happened:** `codescout box recon add --text body -` is the way the recon skill, the bugs box and `box help` teach to give a body. `codescout box frictions note ... --text body -` answered `NOT DONE — bad arguments: unrecognized arguments: --text body -` twice, because `note` takes `--body "..."` or a JSON object on stdin. `box help` says "Input: JSON (arg, @file, stdin); --text FIELD SOURCE" as the general rule.

**What I did:** read `note --help` and re-sent the two notes.

**Worth keeping:** an own verb should take the same body flag as the core verbs.

## Evidence (auto)

- row 519888 · symbols · path_not_found · 2026-12-01 10:38:31.244 · path not found: <project>/src/tools/onboarding — hint: Use tree to explore the directory structure, or symbols(path) to list symbols in a file or directory. Nearest existing d
- row 519884 · call:box recon/lessons · - · 2026-12-01 10:38:29.611 · exit code 2: box codescout/recon has no verb "lessons"; its verbs: none

## Closed

Same finding as the older friction that says `codescout box frictions note` refuses `--text body -`; filed in the same command that searched, before the result was read.
