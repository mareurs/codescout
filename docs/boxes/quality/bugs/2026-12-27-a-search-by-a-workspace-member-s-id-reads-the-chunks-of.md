---
kind: entry
status: open
title: A search by a workspace member's id reads the chunks of another workspace whose member has the same name and an index of its own
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-27 while checking the member search of branch `fix/onboarding-index-and-build-files`, with a Qdrant and two sample workspaces.

In workspace A: `codescout index -p worker` stores the chunks of A/worker under the key `worker`. In workspace B, which also has a member `worker` and has only its root indexed, `search_by_description(project_id="worker")` returned A's `worker/app.py` with no note: the key exists, so the member counts as indexed.

[[2026-12-01-the-code-index-is-keyed-on-project-name-alone-so-two]] made a second `codescout index` under a taken name refuse. The search side has no such check: it does not compare the owner of the key (`src/retrieval/index_owner.rs`) with the directory it searches for.

**Fix idea:** in `root_index_scope` and in the default search, count a key as the project's own only when its recorded owner is this directory (or has no record).
