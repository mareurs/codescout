---
kind: entry
status: done
title: A collection-mode create of a readme carries no collection key and may get the flat-tracker guide
closed: 2026-11-20
created: 2026-11-18
entry_kind: residual
log:
- '2026-11-18 open created codescout:34e22b84-c16c-4cfb-ac74-479aa520d9b5'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
status_since: 2026-11-20
---

A `doc(create, collection=...)` that creates the collection readme (collection mode) returns `{id, abs_path, key}` without `collection`. `names_path_containing` then sees a path under `docs/trackers/` and may deliver the `tracker-conventions` guide. Entry mode is fixed in 830137b4c (A-017 item 4). Left on purpose; it needs a measured case first.
