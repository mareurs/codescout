---
kind: entry
status: duplicate
title: 'doc find with a query answers count 0 in every repository checked: no chunk of the derived index has a vector'
closed: 2026-12-25
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
- '2026-12-25 inbox -> duplicate codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: e02159a1-b687-4bb0-9246-557402b06a93
severity: low
status_since: 2026-12-25
tool: doc
---

Seen 2026-12-25. `codescout call doc '{"action":"find","query":"index refresh","limit":1}'` answers `count: 0` with the hint "0 of the N chunks of this checkout's derived index have a vector made by the current embedding model".

**Where:** five repositories and three linked worktrees, N from 131 to 57763. Both on indexes of schema 5 made by the build of `bf4a102c7` and on indexes of schema 4 that only `99589bf36` had made, so the knowledge graph merge did not cause it. `search_by_description` works in the same repositories.

**Not checked:** whether these vectors are meant to be built without a request, and what `librarian(action="reindex", scope="project")` costs here. No reindex was run.

**Cost:** a query by meaning over the documents reads as "nothing there"; only the hint tells it from a true zero.

## Closed

Same cause as the bug [[2026-12-24-box-find-meaning-ranks-nothing-in-three-repositories-the]]: the derived index had no vectors. In this checkout `doc find` with that query answers 2 items since the reindex of 2026-12-25. What is left is tracked there.
