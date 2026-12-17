---
kind: entry
status: done
title: 'prompt-hamsa move: when codescout migrates its own prompt-hamsa-audit-log, two claude-plugins citations of its Protocol go stale'
closed: 2026-12-17
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Left undone by the claude-plugins move of 2026-11-25:** `buddy/skills/prompt-hamsa/references/eval.md` (line 19) and `docs/templates/eval-pre-registration.md` (line 7) cite codescout's `docs/trackers/prompt-hamsa-audit-log.md` § Protocol (P-1..P-8). codescout moves that tracker into a box with the key `prompt-hamsa` in its plan E7b-2 step 1. After that move the path does not exist, and a reader of the skill or the template cannot find the Protocol.

**To do, in this order:** (1) when codescout has moved it, find where P-1..P-8 now live (a box entry or a research document); (2) change both citations in one claude-plugins commit; (3) `eval.md` is part of the skill, so the change is not live until a buddy release. The bug entry `2026-11-25-prompt-hamsa-records-its-audits-as-augmentation-params-which` in claude-plugins lists this as item 3.

## Closed

Swept 2026-12-17. claude-plugins buddy/skills/prompt-hamsa/references/eval.md:19 and docs/templates/eval-pre-registration.md:7 cite the new research document, which exists. A buddy release was not verified.
