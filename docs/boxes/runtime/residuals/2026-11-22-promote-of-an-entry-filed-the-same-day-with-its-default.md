---
kind: entry
status: done
title: 'promote of an entry filed the same day with its default title is refused: the new key equals the source key (keys are repository-wide)'
closed: 2026-11-23
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
status_since: 2026-11-23
---

`codescout box <src> promote <entry> --to <box>` files the target through that box's `add`. A key is `<created date>-<title slug>` and is unique in the repository, so an entry filed today and promoted today with the title it has gets the key it already has, and the door refuses it. Nothing is written; the refusal prints the full command with `--title '<new title>'`. The live run of 2026-11-22 hit it on the first promote.

**Options:** keep the refusal (the title is what the box functions resolve by, and a made-up suffix becomes a permanent title); or a key suffix in `doc(create)` for a colliding key (the structural fix; it changes key derivation for every writer and needs its own decision); or `promote` retitles on collision.

Plan: `docs/superpowers/plans/2026-11-22-box-promote-and-end.md`, `## Outcome`.

## Closed

Fixed in b70a06a51 (experiments), patch-id a10c3a466594156a8b5882c730fa0381e9a27d44 (git patch-id --stable), the second option of this entry in a form that changes no key derivation: `promote` retitles on collision. When the new entry of a promotion without `--title` gets the key that the source has, `steps` (src/cli/boxes/promote.rs) files the target again once with the title `<source title> (from <source box>)` and a `note:` line says so. A `--title` that was given is never changed, and its collision stays a refusal.

Decided under the lenient box API (adr 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it): the retitled title is permanent, but it says where the lesson came from, and `edit` changes it. Tests: a_key_that_collides_files_the_target_again_with_the_box_in_its_title (unit, a door that collides) and core_promote_of_an_entry_filed_today_retitles_the_target_and_says_so (tests/cli_box.rs, the real door, key 2026-11-23-cache-rule-from-notes).

Not done: a key suffix in `doc(create)` for a colliding key (the structural fix; it changes key derivation for every writer).
