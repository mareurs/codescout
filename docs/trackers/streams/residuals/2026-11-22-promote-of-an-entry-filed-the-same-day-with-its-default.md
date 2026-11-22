---
kind: entry
status: open
title: 'promote of an entry filed the same day with its default title is refused: the new key equals the source key (keys are repository-wide)'
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
status_since: 2026-11-22
---

`codescout box <src> promote <entry> --to <box>` files the target through that box's `add`. A key is `<created date>-<title slug>` and is unique in the repository, so an entry filed today and promoted today with the title it has gets the key it already has, and the door refuses it. Nothing is written; the refusal prints the full command with `--title '<new title>'`. The live run of 2026-11-22 hit it on the first promote.

**Options:** keep the refusal (the title is what the box functions resolve by, and a made-up suffix becomes a permanent title); or a key suffix in `doc(create)` for a colliding key (the structural fix; it changes key derivation for every writer and needs its own decision); or `promote` retitles on collision.

Plan: `docs/superpowers/plans/2026-11-22-box-promote-and-end.md`, `## Outcome`.
