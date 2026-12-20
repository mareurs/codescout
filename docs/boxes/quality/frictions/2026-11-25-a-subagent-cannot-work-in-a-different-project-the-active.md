---
kind: entry
status: fixed-verified
title: 'A subagent cannot work in a different project: the active project is per server, so every call needs a workspace pin and the openers follow the wrong project'
closed: 2026-12-20
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
- '2026-12-20 inbox -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: c6dc4459-895d-4837-9962-75038cf4c23d
severity: med
status_since: 2026-12-20
tool: workspace
---

The operator wanted the companion step of a plan run in claude-plugins from a codescout session. codescout keeps one active project per server process; work in another folder needs workspace=<abs root> on each call, and the bootstrap, the opener and the hooks describe the server's active project. Operator: 'codescout este singleton, merge pe un singur proiect activat. asta e o frictiune pe care tre sa o notam si sa o facem inaintea feature-ului de mai sus.' Repro: from a codescout session ask a subagent to edit ../claude-plugins with codescout tools; it must pin every call and its orientation names codescout. Needed before the horizon entry on a background session that runs a plan in a folder.

## Closed

Fixed (read at the bytes of HEAD 523642634, 2026-12-21) by f95db99c2 and 53ff72b3d (2026-12-02/03): a subagent's `workspace(action=activate)` moves only that subagent and the answer says so. Tests `a_subagent_activate_leaves_the_default_root_alone` (src/server/principal_root_tests.rs:360) and `a_subagent_activate_response_says_whom_it_moved` (:419). Residual: Codex and any client without caller identity must pin `workspace=<absolute root>` on each call (guide workspace-state).
