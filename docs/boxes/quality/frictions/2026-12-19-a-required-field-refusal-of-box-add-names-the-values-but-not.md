---
kind: entry
status: fixing
title: 'A required-field refusal of box add names the values but not the flag: after ''field "severity" is required ... (one of high, medium, low)'' the next call guessed --field severity=medium (10 refusals in 7 sessions, 7 days, one repository)'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (aeac830ca)'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on branch `fix/triage-wave-a-b` in commit `aeac830ca`: missing required fields in `box add` and `box promote` now print a concrete `--<field> <value>` flag hint (with an example enum value when applicable) via shared `required_field_flag_hint`. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
