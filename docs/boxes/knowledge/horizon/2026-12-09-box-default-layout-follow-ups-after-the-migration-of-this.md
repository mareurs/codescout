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

The default layout (five boxes: codescout, quality, knowledge, runtime, knowledge-log) is built and this repository is migrated. What is left (state 2026-12-11):

- Done: the new binary is live; `box:` and `collection:` are in the local `adr` and `sprint` templates (`a72fc52f8`). The skill templates `recon-box`, `pika-box` and `prompt-hamsa` carry `box: codescout` and a `collection:` key too (claude-plugins `main`, `7981291e`); their `box new` calls take the template alone.
- Done: the three groups of identical summaries have their own first sentence (`87bd69305`).
- Done: layout moves in claude-plugins (11 collections) and report-poc (28, merged into local `dev` at `1500664e`). External consumer: `recon/recon` moved to `codescout/recon` and the shared summaries are made unique (external consumer `main` `817c8ad`). The full move of the other 22 external consumer collections is a separate idea: [[2026-12-11-consumer-move-its-22-collections-into-the-five-default-boxes]].
- Done: `claude-plugins/tests/acceptance/scribe-fork/run.sh` names `quality/bugs`.
- Done: `box mv` keeps a box readme that holds text (`70dc0bc50`, verified 2026-12-11).
- Open: a fresh project never sees the filing rule of a box that holds one collection, because the root view prints a box summary only for a box of several collections. Goal 1 of the layout spec has this gap.
- Open: folds and deferred minors: a singleton `box:` is silently ignored; the template-list header, `typed_help`, `scratch.rs` and `skeleton/root-index.md` teach only `<box>/<collection>`; ended collections still draw notes.
- Open: nothing of the layout work is pushed (codescout `experiments`, claude-plugins `main`, external consumer `main`, report-poc `dev`).
