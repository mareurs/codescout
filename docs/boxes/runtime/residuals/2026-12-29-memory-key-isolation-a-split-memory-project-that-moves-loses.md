---
kind: entry
status: wontfix
title: '[memory-key-isolation] A split memory project that moves loses sight of its later facts'
closed: 2026-12-30
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> wontfix codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

**Handed off from:** `memory-key-isolation` (`87efd9c4-9990-43f8-93db-00e3c684a59e`, `2026-12-29-a-split-memory-project-that-moves-loses-sight-of-its-later`)

The key `<name>~<path hash>` follows the directory (src/memory/checkout.rs, Holder::key). After a move, `migrate-memories --in-place` files the topics again and copies the facts from before the split; facts remembered after it stay under the old key and no command reads them. The manual says so.
**Next step:** a way to name the old key, for example a command that moves points from one key to another.
**Stops it:** a new surface, outside the brief; belongs with the ADR for the split key.

**Promoted from:** scratch box of session 9bb52739-139c-415c-b94d-93334dcc2d2c, entry 2026-12-29-memory-key-isolation-a-split-memory-project-that-moves-loses

## Closed

Operator, 2026-12-30: a command that moves a key is a new surface and no real case is known. The manual states the limit. Reopen when a project meets it.
