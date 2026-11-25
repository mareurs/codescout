---
kind: entry
status: in-force
title: Onboarding Subagent Project-Scope Collision
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- During parallel force-onboarding, subagents may overwrite each other's memories in the `codescout` project slot (last writer wins when several share the focused project).
- After onboarding, verify with `memory(action="read", project_id="codescout", topic="project-overview")` that the content is about codescout and not a fixture crate.
