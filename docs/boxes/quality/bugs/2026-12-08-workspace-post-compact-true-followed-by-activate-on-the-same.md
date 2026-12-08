---
kind: entry
status: open
title: workspace(post_compact=true) followed by activate on the same home root sends the whole bootstrap guide twice
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-12-08
anchors:
- src/tools/config/mod.rs sha256:ee1686ea11134d4a76d569b56714de8f4381db5add4e41753a39e3ba7a042891
---

## Symptom

Observed once, 2026-12-08, Claude Code with the companion plugin, one server process. After a compaction, `workspace(post_compact=true)` returned with the whole `project-activation-bootstrap` guide ("First call this session"). The next call, `workspace(action="activate")` on the home root, answered "nothing changed" and carried the whole guide again (1857 B at that time).

## Expected

`src/prompts/guides/workspace-state.md`: with the companion hook, a same-project activation keeps the set of guides already delivered.

## What is known

`ActivateProject` clears the whole guide ledger when `rendezvous_active()` is false (`src/tools/config/mod.rs`, the `led.clear(RearmCause::Activate)` branch). The server slot file of that session held a `hook_at` stamp, so it is not established that this branch ran. Cause unknown; not reproduced a second time.

## Resume

Reproduce with a tool-call test: post_compact, then activate on home, and read which `RearmCause` the ledger records.
