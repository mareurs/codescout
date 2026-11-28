---
kind: entry
status: fixed-verified
title: 'doc create of a new box has no one documented shape: collection with rel_path is refused, kind collection with collection is refused, and only kind collection with rel_path works'
tags:
- docs
closed: 2026-11-28
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 0bed4486-6e89-40e4-a3bd-d29d9c5c4294
severity: low
status_since: 2026-11-28
tool: call:doc
---

Task B5 of the repo-memories S1 plan gave the call as {action:create, kind:collection, collection:laws, rel_path:docs/boxes/knowledge/laws/readme.md, ...}. It failed twice in a row: first with 'an entry's path comes from its collection and title, so collection takes no rel_path', then, after rel_path was removed, with 'kind collection is not an entry kind, and collection makes an entry'. The shape that works is kind collection plus rel_path and no collection key (the tests of src/memory/intent/boxes.rs use it, make_box). Both messages are right but neither names the working shape, and codescout call doc has no help action to read it (see the open entry on that). Wanted: the second refusal names the shape that makes a box.

## Evidence (auto)

- row 431216 · call:doc · - · 2026-11-23 18:08:26.005 · kind "collection" is not an entry kind, and `collection` makes an entry; pass the entry kind in `kind`
- row 431211 · call:doc · - · 2026-11-23 18:08:17.563 · an entry's path comes from its collection and title, so `collection` takes no `rel_path`; remove rel_path

## Closed

Fixed in 845b6d3e1 (patch-id 8bab5da71ec7) on experiments, reviewed by an Opus reviewer and green in the gate: Both frictions were real and are fixed. (1) In entry_args, kind=="collection" is now checked before the rel_path check. The refusal reads: kind "collection" makes a collection and takes no `collection` key; drop `collection` and pass rel_path="docs/boxes/<box>/<collection>/readme.md". The plain rel_
