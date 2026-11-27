---
kind: entry
status: fixed-verified
title: 'box migrate: a dry run with only by-hand items says to run --apply'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

When the plan holds only items that need a manual fix, the dry run still ends with the line to run --apply. Apply then has nothing to do, so the line sends the operator to a step that changes nothing.

## Closed

Fixed by df56b7c81. Reproduced: after a full migrate, a file whose frontmatter cites an old path gives a plan of one by-hand item and nothing else; the dry run summary ended with "a dry run, nothing written: run codescout box migrate --apply" although --apply had nothing to write. RelayoutPlan::nothing_to_write now leaves the by-hand items out and Work::nothing_to_apply uses it in render and in the early exit of --apply, so the dry run says "nothing to migrate except the 1 by-hand item(s) above". Test: a_plan_of_by_hand_items_alone_does_not_say_to_run_apply (red before, green now); cli::boxes:: and lifecycle::relayout 982 passed. Not checked: an --apply run on such a plan end to end beyond the unit test.
