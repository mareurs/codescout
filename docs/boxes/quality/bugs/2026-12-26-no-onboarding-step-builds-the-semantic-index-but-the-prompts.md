---
kind: entry
status: fixed
title: No onboarding step builds the semantic index, but the prompts ask for search_by_description
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> taken codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 taken -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-26 in a first run on a sample workspace (binary of 32b1d3af8). The project prompts ask for concept queries and for `search_by_description` examples in the memory `architecture`. The call answered:

`No chunks are indexed under project id "shopkit", and no project of this workspace holds any, so nothing could match. Run codescout index.`

No step of the onboarding names `codescout index`. The prompt names `grep` as the fallback, so the run goes on; the examples in the memories are then not checked.

## Closed

Fixed in `d3c5e7eaf` and `83e999bee` (merged into `experiments` at `51e98cafa`).

- With no index, step 2 of a workspace onboarding runs `codescout index` before the project prompts are read; the gathered data names the command too.
- The index step alone did not help: an index at the root stores no chunks under a member's id, so `search_by_description(project_id=<member>)` still found nothing. Such a search now is the default search of the workspace root, narrowed to the member's directory, and `scope_note` says so. A session focused on the member and a linked worktree are covered.
- Checked live on a sample workspace with a Qdrant (branch binary), and by an independent review in two rounds. Left open: [[2026-12-27-a-search-by-a-workspace-member-s-id-reads-the-chunks-of]].

**Fix provenance**

- **SHA:** `d3c5e7eaffab1ff3c92afa6d579b0801d51ac046` (`experiments`)
- **patch-id:** `d9ad179ef0cc0cbb855ce7cea4e4679592e130dd`
- **SHA:** `83e999beeedd6211b6a16d1f9e2e3aa8c9af2c39` (`experiments`)
- **patch-id:** `4891c78720c8d1c69cc468ea96d2f348e520e181`
