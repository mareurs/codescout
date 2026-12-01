---
kind: entry
status: fixed
title: The code index is keyed on [project] name alone, so two checkouts with one name delete and return each other's chunks
anchors:
- src/agent/mod.rs sha256:8ba8fdb1268b9a55f6343d05ead4f2ffeb02ace6bbb7e86a57abac792d9b7fa9
closed: 2026-12-01
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-01 landed -> fixed codescout:anonymous'
severity: high
status_since: 2026-12-01
---

**Summary:** The code index is keyed on `[project] name` alone. Two checkouts with the same name (default: the directory name) share one set of chunks in Qdrant. Indexing one deletes the other's chunks, and a search in one can return the other's code. No message names the collision.

**Symptom (verbatim, 2026-12-01, binary `cfdc0d911`):**

```
a        added=1 updated=0 deleted=0
b        added=1 updated=0 deleted=1
a again  added=1 updated=0 deleted=1
```

**Reproduction:** `git rev-parse HEAD` = `71adaf041` at the time. Two new git directories `a` and `b`, each with one different `.py` file and the same `name` in `.codescout/project.toml`. Run `codescout index --project .` in `a`, then `b`, then `a`. After that the store holds only `only_a.py`. My name was unique to the test and I removed its points.

**Root cause:** `ActiveProject::project_id` (`src/agent/mod.rs:513`) returns `config.project.name`. `Commands::Index` (`src/main.rs:597`) uses it, unless a workspace member id applies, and `sync_project` deletes every chunk of that id that the walked tree does not hold.

**Evidence:** found while indexing a fixture named `widgetsvc`, the name that every copy of the eval fixtures uses: the index answered `added=0 deleted=77`. The 77 chunks were not recorded, so I do not know which files they were. After it the store holds exactly the fixture's 274 files.

**Fix:** `cab0088d3` (`experiments`). The key stays `[project] name`. `sync_project` (a project sync on Qdrant, `record_index_state` and not `lite`) now claims the name for the repository in `src/retrieval/index_owner.rs` and refuses when another repository holds it, naming both and the remedy. The owner is the main checkout (`worktree_main_root`), so a linked worktree keeps the main + delta overlay. Not checked: a library sync, a sqlite-vec store (one per checkout). The record is one file per name in the per-user data directory, so it covers one machine, and is taken over when the recorded owner directory is gone. An index written before this change has no record: the first repository to sync afterwards becomes the owner, right or wrong.

**Tests added:** six in `retrieval::index_owner::tests` and `retrieval::sync::tests::sync_project_refuses_a_second_repository_with_the_same_project_name`. With the `claim` call removed from `sync_project` the sync test fails. Not run: a real Qdrant, and the reproduction of this entry with two directories.

**Resume:** run the reproduction of this entry on a `server-stack` binary with a Qdrant; the second `codescout index` must refuse. Then `close … fixed`. Open: `bin/sync_project.rs` and the other sync callers pass `record_index_state: true`, so they are checked; whether the dashboard should show the owner is not decided.

## Fix provenance

- **SHA:** `cab0088d37f52c7009d212a9c81903335a94481a` (`experiments`)
- **patch-id:** `674d25b887576d4995240bfd701b85084ef93ab6`

## Closed

Reproduced end to end on a server-stack binary against the local Qdrant, with a private XDG_DATA_HOME: two git directories a and b, same [project] name, one different .py file each. codescout index in a: added=1. In b: refused, naming both repositories, the remedy (rename under [project], or delete the named owner record) and "Nothing was changed". In a again: added=0 deleted=0, so a's chunk survived. The test point was deleted from code_chunks afterwards. Fix cab0088d3. Not checked: a sqlite-vec store (one per checkout), the dashboard owner display.
