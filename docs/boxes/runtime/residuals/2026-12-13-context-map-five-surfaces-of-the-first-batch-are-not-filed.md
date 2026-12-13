---
kind: entry
status: done
title: 'Context map: five surfaces of the first batch are not filed'
closed: 2026-12-13
created: 2026-12-13
direction: box
entry_kind: residual
log:
- '2026-12-13 open created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 open -> done codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: docs/superpowers/specs/2026-12-13-context-map-box-design.md
status_since: 2026-12-13
---

The first batch left five surfaces out, on purpose, and the review accepted it.

- The readme card as the reader sees it. The design table listed it; the plan dropped it without a call.
- The `[codescout] paths are relative to` note.
- The build notification (`src/server.rs:1457-1461`).
- The refusal notifications.
- `build_system_prompt_draft`.

What would close it: one entry per surface, each with its reader, its timing, its feed and its anchors, or a `dropped` call for each with the reason. `hot_cap` is 40, so 16 entries leave room.

## Closed

Four of the five are filed in context-engineering/context-map: the path note, the build notice, the system prompt draft and the box core card with the open view. The fifth, "refusal notifications", names no surface that the code has: refusals are the `refusal` entry (`Guidance`, `RecoverableError`, `src/error.rs`), which exists since the first batch.
