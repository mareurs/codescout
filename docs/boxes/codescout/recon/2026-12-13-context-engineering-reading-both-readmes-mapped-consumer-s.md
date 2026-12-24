---
kind: entry
status: done
title: 'context-engineering: reading both readmes mapped external consumer''s architecture collection onto knowledge/context-map instead of copying it'
closed: 2026-12-24
created: 2026-12-13
entry_kind: win
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the operator asked for the external consumer box `context-engineering` "the same, adapted". External consumer has two collections: `lessons` and `architecture` (kind `surface`, field `reader`, anchored at the file that holds the text). Reading `docs/boxes/context-engineering/context-map/readme.md` here showed the same model: kind `surface`, `reader` required, `anchored_kinds: [surface]`.

**What I did:** made only `claude-patterns`, on the `lessons` model, and pointed the box readme at `context-engineering/context-map` for the map role (`7a91c2914`).

**Without it:** a second collection of surfaces, anchored at the same prompt files as `context-engineering/context-map`, so each prompt change would flag two entries in two boxes, against IRON LAW 1 ("One model and one method per job").

**Worth keeping:** when a box is copied from another repository, map each of its collections onto the target's existing ones before making any.

## Closed

The work it describes has ended. One box copy decision. (commit 7a91c2914)
