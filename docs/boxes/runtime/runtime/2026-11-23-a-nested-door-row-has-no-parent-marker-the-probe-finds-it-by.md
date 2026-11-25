---
kind: entry
status: open
title: 'A nested door row has no parent marker: the probe finds it by interval containment'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
status_since: 2026-11-23
topics:
- door-rows
---

**Decision for the operator.** Record on a door row which door row (or process) called it, so that a nested call is known, not inferred.

**Today.** `friction-probe.py` marks a row nested in `mark_nested()` when its `[started_at, called_at]` interval lies inside another door row's interval of the same conversation. Measured 2026-11-23 over the last 3 days: 2,759 of 6,592 door rows are nested; the tightest parent of each is a script verb or a `codescout py` script (`frictions/check` 926, `adr/check` 860, `repoint.py` 415, `body_edit.py` 140, `bugs/import` 123, `adr/heal` 117). The rule has one known false positive: a sibling call of the same conversation strictly inside a longer door call.

**What a marker adds.** An exact nesting, no false positive, and a way to attribute a failed inner call to the verb that made it.

**Cost.** The verb helper (`src/cli/py/codescout.py`) would pass the parent's id in an environment variable and the recorder would store it: a column and a migration.
