---
kind: entry
status: done
title: The migration record is a lifecycle stream, context-migration
anchors:
- docs/boxes/runtime/context-migration/readme.md sha256:dada2fcc738a794494370684d4bc7fe3d26a4a4b58f7c52a1db3ee4e352106ea
closed: 2026-12-17
created: 2026-11-15
entry_kind: decision
log:
- '2026-11-22 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-25 open confirmed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-25 open confirmed codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-28 open confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-17 open -> done codescout:post-release-d16'
- '2026-12-20 done confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
status_since: 2026-12-20
---

Decision (2026-11-15, the operator, in the session that built the hot view): the record of the tracker migration is a lifecycle stream named `context-migration`, not a flat tracker. Reason: we dogfood. A flat tracker would add one more file to the 81 that must be migrated, and a stream is the thing we are building; its session-start hot view is the first live test of the hot path.

Cost if wrong: a collection key cannot be renamed until the identity line's Plan E, so a different name later means a move by hand.

How to use it: one entry per fact; kinds `lesson`, `friction`, `script`, `decision`, `win`, `residual`; statuses `open`, `blocked` (needs `revisit_by`), `done`, `promoted`, `dropped`, `superseded`.

## Reaffirmed

2026-11-25: 2026-11-25: the box now also takes the claude-plugins migration entries (kinds win and residual and status dropped added). The name and the stream form still hold.

2026-11-25: The readme moved to docs/boxes/runtime/context-migration/ in the box migration and gained `lifetime: stream`; the decision (the migration record is a stream) holds, so the anchor is re-taken on the moved readme.

2026-11-28: The readme lost one clause (the entry says why a dropped item was dropped); the migration record is still one lifecycle stream.

2026-12-20: The readme changed in one sentence: `blocked` names what it waits on in `revisit_when`, or a date in `revisit_by`. The "How to use it" line above still says `blocked` needs `revisit_by`; the readme is the rule. The migration record is still one lifecycle stream.

## Closed

The readme of this collection is the decision (`lifetime: stream`). The cost-if-wrong note is stale: `codescout box mv` now renames a collection and repoints its citations. Checked 2026-12-17.
