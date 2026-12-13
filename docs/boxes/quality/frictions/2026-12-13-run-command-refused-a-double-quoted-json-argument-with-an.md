---
kind: entry
status: not-a-friction
title: run_command refused a double-quoted JSON argument with an intended $ and no backticks, and needed acknowledge_risk
closed: 2026-12-13
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 inbox -> not-a-friction codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-13
tool: run_command
---

**What happened (2026-12-13, session 38ed83f7):** a loop over five box entries ran `codescout box <c> edit $k "{\"fields\":{\"promoted_to\":\"knowledge/horizon/$t\",\"marked_by\":\"operator\"}}"`. `run_command` refused it before it ran: "the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it". The expansion of `$t` was intended and the JSON held no backtick. The retry with `acknowledge_risk=true` ran all 15 calls correctly.

**Cost:** one refused call. The hint was clear and the fix was one flag.

**Thought:** the guard could pass a double-quoted JSON whose only `$` are `$name` references to shell variables set in the same command, and no backtick; that is the loop case. Low priority: the refusal is cheap and protects the common mistake.

## Closed

By the readme's rule a gate obeyed on the next call is healthy teaching: the refusal named the risk and the fix, and one retry with acknowledge_risk ran all 15 calls. Kept for the record of the loop case.
