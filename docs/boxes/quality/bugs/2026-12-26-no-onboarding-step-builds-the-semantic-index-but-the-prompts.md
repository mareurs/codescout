---
kind: entry
status: taken
title: No onboarding step builds the semantic index, but the prompts ask for search_by_description
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> taken codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-26 in a first run on a sample workspace (binary of 32b1d3af8). The project prompts ask for concept queries and for `search_by_description` examples in the memory `architecture`. The call answered:

`No chunks are indexed under project id "shopkit", and no project of this workspace holds any, so nothing could match. Run codescout index.`

No step of the onboarding names `codescout index`. The prompt names `grep` as the fallback, so the run goes on; the examples in the memories are then not checked.
