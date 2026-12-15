---
kind: entry
status: fixed-verified
title: doc get refuses links_direction="incoming"; only in/out/both are read, though an agent guesses incoming
closed: 2026-12-15
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 475155e2-5664-42bc-ae5e-c201e7800a13
severity: low
status_since: 2026-12-15
tool: doc
---

## Evidence (auto)

- row 578328 · call:doc · - · 2026-12-13 10:11:44.236 · invalid links_direction 'incoming' — must be "out", "in", or "both"
- row 578326 · call:doc · - · 2026-12-13 10:11:41.417 · invalid links_direction 'incoming' — must be "out", "in", or "both"

## Closed

Fixed on experiments (7a621541d): incoming and outgoing now mean in and out; gate green.
