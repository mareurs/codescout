---
kind: entry
status: recorded
title: 'T-31: `memory(write)` used to ADD to a topic, which replaces it wholesale'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-31
**Tool:** memory
**Verdict:** wrong-tool
**Session:** cross-machine catalog restore, 2026-08-28
**Summary:** Called memory(action="write", topic="gotchas") to ADD two sections. It replaces the topic wholesale: 391 lines / 17 sections became 66 / 2, an 83% loss, returned as a bare {"status": "ok"}. The correct tool was edit_markdown on .codescout/memories/<topic>.md, which is what the recovery used. Recovered only because the file is git-tracked; the .anchors.toml sidecar churns too and must be restored with it.
**Prompt gap:** `write` is listed beside `read` with no note that it is destructive, and there is no `append` action to reach for instead — a caller who has just READ a topic and wants to add to it has exactly one verb, and it silently means replace. The artifact side already solved this (50% body-shrink guard + force=true). Bug: docs/issues/2026-08-28-memory-write-has-no-shrink-guard.md

### T-31 — `memory(write)` used to ADD to a topic, which replaces it wholesale

**Session:** cross-machine catalog restore, 2026-08-28  
**Tool:** `memory`  
**Verdict:** wrong-tool

Called `memory(action="write", topic="gotchas", content=<two new sections>)` intending
to append. It replaces the topic: **391 lines / 17 sections became 66 / 2** — an 83%
loss — and returned a bare `{"status": "ok"}`. Fifteen sections including
`MCP Binary Symlink`, `Cherry-Pick SHA Discipline` and `Kotlin LSP Circuit-Breaker`
were destroyed.

The correct tool was `edit_markdown` on `.codescout/memories/<topic>.md`, which is
exactly what the recovery used. Recovered only because the file is git-tracked —
timing, not a defence — and the `.anchors.toml` sidecar churns alongside, so a
restore must take both files.

**Prompt gap.** `write` is listed beside `read` with no note that it is destructive,
and there is **no `append` action** to reach for instead. A caller who has just READ a
topic and wants to add to it has exactly one verb, and it silently means replace. The
artifact side already solved this: `artifact(update, patch={body})` carries a 50%
shrink guard needing `force=true` and emits a `field_patch` event with
`prev_bytes`/`new_bytes`. `src/tools/memory/mod.rs` has no equivalent — a grep for
`shrink|prev_bytes|guard|truncat` finds only output-side hits.

Filed: `docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md`
— **fixed and archived the same day** (`experiments` `5b7b82cc`, patch-id
`4477be7feb16fad3ff16b9dfabaa1e884a3ca53e`). The tool now refuses a write that
would drop a topic below half its bytes, unless `force=true`. The wrong-tool call
this entry records is the one that motivated the guard.
