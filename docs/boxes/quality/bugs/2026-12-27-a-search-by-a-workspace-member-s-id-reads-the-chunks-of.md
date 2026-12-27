---
kind: entry
status: fixed
title: A search by a workspace member's id reads the chunks of another workspace whose member has the same name and an index of its own
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-27 while checking the member search of branch `fix/onboarding-index-and-build-files`, with a Qdrant and two sample workspaces.

In workspace A: `codescout index -p worker` stores the chunks of A/worker under the key `worker`. In workspace B, which also has a member `worker` and has only its root indexed, `search_by_description(project_id="worker")` returned A's `worker/app.py` with no note: the key exists, so the member counts as indexed.

[[2026-12-01-the-code-index-is-keyed-on-project-name-alone-so-two]] made a second `codescout index` under a taken name refuse. The search side has no such check: it does not compare the owner of the key (`src/retrieval/index_owner.rs`) with the directory it searches for.

**Fix idea:** in `root_index_scope` and in the default search, count a key as the project's own only when its recorded owner is this directory (or has no record).

## Closed

Fixed in `56feafbe5`, merged to `experiments` in `7fc40585e`; not yet in an installed binary.

The bug was wider than its title: no reader asked who owns an index, so a second repository with the same `[project] name` got the first one's files in its default search too.

Now `index_owner::other_owner` decides for the member search, the default search, the empty-page hint, the activation status, the onboarding probe and `codescout index --status`. A member falls back to its workspace root's index; a root gets an empty page that names the owner and the remedy. No record, or an owner directory that is gone, counts as own, so an index built before 2026-12-01 is still read without a check. An explicit `project_id` that names no project of the workspace still searches that index.

Checked: 5 new tests failed before the fix; 1,638 tests of the touched areas pass; clippy clean for server-stack, lean and local-embed. Live with a server-stack build, a Qdrant and a private XDG_DATA_HOME: two workspaces with a member of one name, and two repositories of one name, gave the answers above; the sample points are deleted. Not checked live: the activation status and the onboarding probe.

Left: [[2026-12-27-a-memory-write-takes-its-semantic-anchors-from-the-index-of]].
