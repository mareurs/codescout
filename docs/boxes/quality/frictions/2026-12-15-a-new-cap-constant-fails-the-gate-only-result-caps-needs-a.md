---
kind: entry
status: inbox
title: 'A new cap constant fails the gate only: result_caps needs a cap-class line and a ProbeRow, and a targeted test run never says so'
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
session: 51591e0b-6238-49fd-9e2d-25dbbe0271a7
severity: low
status_since: 2026-12-15
tool: gate.sh
---

Adding CHANGES_CAP (a RESULT_CAP) passed the implementer's targeted suites (boxes::, cli_box, clippy) and failed only ./scripts/gate.sh at tests/result_caps.rs every_cap_constant_is_classified, 10 minutes later and after a re-review. The failure text is clear, but nothing earlier points at it. Remedy: the plan or SDD implementer brief template names 'a new const bound that cuts a result: run cargo test --test result_caps and add the annotation and ProbeRow', or clippy/fmt step runs it. Cost: one gate run (10 min) and a re-run.
