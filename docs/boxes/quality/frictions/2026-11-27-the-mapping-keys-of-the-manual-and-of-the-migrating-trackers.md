---
kind: entry
status: inbox
title: The mapping keys of the manual and of the migrating-trackers skill differ from the binary's
tags:
- trackers
- docs
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: med
status_since: 2026-11-27
tool: trackers apply
---

The manual (docs/manual/src/concepts/tracker-migration.md, The mapping file) and the migrating-trackers skill give target.lifecycle, target.key and target.archived. The binary refused each: 'target.key is not a key of the mapping: set target.collection', 'target.archived is not a key of the mapping: set target.ended = true', then 'only a stream ends. Set target.lifetime = stream', then 'exit_when is required for a stream'. One check call per refusal, four calls. The skill says the binary and the manual win, but the two disagree. Wanted: the manual and the skill print the keys the binary reads (a stream: lifetime, collection, ended, schema.exit_when), or the binary names all four problems in one refusal.
