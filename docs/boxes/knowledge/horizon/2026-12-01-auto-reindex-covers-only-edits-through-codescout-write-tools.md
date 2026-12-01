---
kind: entry
status: open
title: Auto-reindex covers only edits through codescout write tools; a watcher or a git-state check at search time would cover edits made any other way
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:anonymous'
source: session 2026-12-01 auto-reindex, residual of the semantic_search bug
status_since: 2026-12-01
when: later
---

**Idea:** Auto-reindex starts only from the codescout write tools, through `Agent/mark_file_dirty_for`. An edit made any other way leaves the index stale: native `Edit`, a shell command, a formatter, `git checkout` or `git pull`, or another session. A filesystem watcher, or a check of the git tree state at search time, would cover those writes.

**Cost against the iron laws:** it adds a second trigger beside the write-tool one (law 1, simplicity). A watcher over a large tree has a known fan-out hazard (memory `rust-analyzer-watcher-symlink-fanout`).

**Not measured:** how often files change outside the write tools in real sessions. Measure that first, from `usage.db` against `git log`, before any design.

**Debate:** one trigger (watcher only) or two (write tools plus watcher).
