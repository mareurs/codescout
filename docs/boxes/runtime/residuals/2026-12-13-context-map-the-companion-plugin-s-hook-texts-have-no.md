---
kind: entry
status: open
title: 'Context map: the companion plugin''s hook texts have no entries, because an anchor cannot leave the repository'
created: 2026-12-13
direction: box
entry_kind: residual
log:
- '2026-12-13 open created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: docs/superpowers/specs/2026-12-13-context-map-box-design.md
status_since: 2026-12-13
---

The `context-engineering/context-map` box holds 16 anchored `surface` entries. The texts that `../claude-plugins/codescout-companion/` hooks print (`[cs-hint]`, `[cs-verified]`, the SessionStart block) are surfaces too, but no entry covers them.

Where it came from: `parse_target` refuses a `..` or an absolute path (`src/librarian/lifecycle/anchor/mod.rs`), so no anchor can name a file of the sibling repository. A scratch repository confirmed both refusals.

What would close it: one of two calls. Either file unanchored entries that cite `<repo>:<sha>`, or make a collection from the same `context-map` template in `claude-plugins`. The second keeps the drift check; the first costs no new collection. Also open: whether the librarian reads a path link from a design doc as a reflink.
