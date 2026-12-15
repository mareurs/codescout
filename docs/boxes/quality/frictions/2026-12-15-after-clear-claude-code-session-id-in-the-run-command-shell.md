---
kind: entry
status: fixed-verified
title: After /clear, CLAUDE_CODE_SESSION_ID in the run_command shell is the old id, so 'box scratch list/close' without --session finds no box
closed: 2026-12-15
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
- '2026-12-15 inbox -> fixed-verified codescout:01376d85-1593-4ba8-887b-da3c06742885'
session: c01701c7-14f5-4008-a7b8-d572b5c7479f
severity: low
status_since: 2026-12-15
tool: run_command
---

## Evidence (auto)

- row 618530 · call:box scratch/close · - · 2026-12-15 13:30:35.833 · exit code 2: this session has no scratch box yet; codescout box scratch add --title <t> makes it

## Closed

Fixed in 505a49234. Verified after /clear: CLAUDE_CODE_SESSION_ID equals the id in list_sessions (01376d85-1593-4ba8-887b-da3c06742885), and 'box scratch list' without --session finds the new session's plan.
