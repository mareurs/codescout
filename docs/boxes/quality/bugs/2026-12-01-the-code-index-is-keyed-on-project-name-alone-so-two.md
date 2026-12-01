---
kind: entry
status: open
title: The code index is keyed on [project] name alone, so two checkouts with one name delete and return each other's chunks
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
severity: high
status_since: 2026-12-01
anchors:
- src/agent/mod.rs sha256:8ba8fdb1268b9a55f6343d05ead4f2ffeb02ace6bbb7e86a57abac792d9b7fa9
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

**Fix:** not done. The key needs the checkout, or a collision must be refused or named. The `repo_name` check in onboarding compares repository names, not this key; I did not check whether it can be reused.

**Resume:** decide the key, and what a rename of `[project] name` does to the stored chunks.
