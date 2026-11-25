---
kind: entry
status: done
title: Project 2 has a baseline but no decision rule
closed: 2026-11-21
created: 2026-11-18
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-21
---

**What is open:** project 2, taking `doc` actions out of the MCP surface, is not started. Its first input is filed: the measurement `2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days` (14 days: `doc` through MCP 6132 calls from 131 sessions; `codescout py` 60 runs from 7 sessions). The `codescout py` counts are lower bounds, and they are still small. No rule yet says which `doc` actions may leave the surface, or what use of `codescout py` and `call doc` must be seen first.

**What would close it:** a decision entry that names the rule (which actions, what threshold, what window), then a second measurement against it with `codescout box residuals measure-usage`.

**Closed 2026-11-21 (operator: 'ok'):** the rule of step 2 was already set in [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]]. The rule of step 6 is [[2026-11-21-project-2-step-6-an-action-leaves-the-mcp-list-when-it-had]]. The second measurement runs with `measure-usage --since` and `--exclude-session` (landed at `c032220ce`).
