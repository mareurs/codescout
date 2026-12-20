---
kind: entry
status: fixed-verified
title: 'A required-field refusal of box add names the values but not the flag: after ''field "severity" is required ... (one of high, medium, low)'' the next call guessed --field severity=medium (10 refusals in 7 sessions, 7 days, one repository)'
closed: 2026-12-20
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-20 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on `experiments` in commit `99df043b2` (test fixture fixed in `7b097165a`, `3c4c5daff`): missing required fields in `box add` and `box promote` now print a concrete `--<field> <value>` flag hint (with an example enum value when applicable) via shared `required_field_flag_hint`. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix 99df043b2): `box quality/bugs add` without severity answers `field "severity" is required ...` and then `pass --severity <value> on the command line (e.g. --severity high)`, so the refusal names the flag. Residual: none.
