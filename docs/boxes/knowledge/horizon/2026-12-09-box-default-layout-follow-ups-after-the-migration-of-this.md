---
kind: entry
status: open
title: 'Box default layout: follow-ups after the migration of this repository'
created: 2026-12-09
entry_kind: direction
log:
- '2026-12-09 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
status_since: 2026-12-09
---

The default layout (five boxes: codescout, quality, knowledge, runtime, knowledge-log) is built and this repository is migrated. What is left:

- Run `./scripts/rb.sh`, then `/mcp`. Only the new binary prints `layout notes` in `box check`. After that, add `box: knowledge` and `collection: adr` to `.codescout/box/templates/adr/readme.md` and `box: knowledge-log` to `.codescout/box/templates/sprint/readme.md`. The old binary refuses the key `box:` as an unknown key.
- Give the three groups of identical summaries (`knowledge/probes` and `runtime/probes`; `copilot`, `opencode`, `codex`; the `*-session-log` collections of `knowledge-log`) a summary of their own, or accept the notes.
- Layout plans for claude-plugins, MRV-poc and overseer. Overseer hard-codes `runtime/work-streams` and `overseer/rulings`.
- `claude-plugins/tests/acceptance/scribe-fork/run.sh:52,55`: `box new issues bugs` now makes `quality/bugs`. Skill bundles that add `box: codescout` need the new binary first.
- A fresh project never sees the filing rule of a box that holds one collection, because the root view prints a box summary only for a box of several collections. Goal 1 of the layout spec has this gap.
- Folds, and minors that were deferred: a singleton `box:` is silently ignored; the template-list header, `typed_help`, `scratch.rs` and `skeleton/root-index.md` teach only `<box>/<collection>`; ended collections still draw notes.
