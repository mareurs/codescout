---
kind: entry
status: fixed-verified
title: 'memory(delete) answers ok even when the index point was not removed: the store error is discarded (let _ = store.delete in src/tools/memory/mod.rs), so the caller must run index --verify; found by reading, no failure was seen'
closed: 2026-12-29
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 11524cc6-514a-433f-9da3-1e332885a596
severity: low
status_since: 2026-12-29
tool: memory
---

No detail given.

## Now

Fixed on `experiments` in merge `78bb512d5` (`memory-delete-store-warning`, commits `f58403bee`, `cd88a8631`, `d853fcae7`):
- `memory(action="delete")` (`src/tools/memory/mod.rs`) now surfaces store failures across all four steps (key, open, claim, delete) as `{"status":"ok","warnings":[...]}` + log line with empirically verified remedies (`repeat this delete`, or `write the topic here again, then delete it again` when main/another layout holds a copy), while clean deletes stay plain `"ok"`. Also warns when deleting by `project_id` leaves another layout's copy intact (`cd88a8631`), routes `DELETE /api/memories/{topic}` (`src/dashboard/api/memories.rs`) through the memory tool's delete (`d853fcae7`), and documents the warning output in `docs/manual/src/tools/memory.md`.
- Verified: `243` tests (`dashboard::` + `tools::memory::` with `--features dashboard`), `manual_toc` `2/2`, `clippy --lib --tests -D warnings`, `--no-default-features` with/without `dashboard`, and Opus reviews.
- Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed build 2fa194028 (2026-12-29): running memory(action="delete", topic="probe") over MCP stdio with QDRANT_URL=http://127.0.0.1:1 deleted the disk file and returned status="ok" with warnings naming the connection-refused store error and the "repeat this delete" remedy.
