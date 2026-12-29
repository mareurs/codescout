---
kind: entry
status: open
title: '[memory-key-isolation] A split memory project that moves loses sight of its later facts'
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-29
---

**Handed off from:** `memory-key-isolation` (`87efd9c4-9990-43f8-93db-00e3c684a59e`, `2026-12-29-a-split-memory-project-that-moves-loses-sight-of-its-later`)

The key `<name>~<path hash>` follows the directory (src/memory/checkout.rs, Holder::key). After a move, `migrate-memories --in-place` files the topics again and copies the facts from before the split; facts remembered after it stay under the old key and no command reads them. The manual says so.
**Next step:** a way to name the old key, for example a command that moves points from one key to another.
**Stops it:** a new surface, outside the brief; belongs with the ADR for the split key.

**Promoted from:** scratch box of session 9bb52739-139c-415c-b94d-93334dcc2d2c, entry 2026-12-29-memory-key-isolation-a-split-memory-project-that-moves-loses
