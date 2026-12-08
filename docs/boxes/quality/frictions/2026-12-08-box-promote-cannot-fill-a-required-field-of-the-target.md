---
kind: entry
status: duplicate
title: box promote cannot fill a required field of the target readme (severity, confidence)
tags:
- box
closed: 2026-12-08
created: 2026-12-08
entry_kind: friction
friction_kind: other
log:
- '2026-12-08 inbox created codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
- '2026-12-08 inbox -> duplicate codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
session: 22d18c64-6c1b-4f9f-89ef-29efcb9a43bd
severity: med
status_since: 2026-12-08
tool: box
---

Found 2026-12-08 in the carbon-migration sweep. `box <src> promote <entry> --to bugs --kind bug` refuses: field "severity" is required by the collection readme and the entry has none. `--to adr --kind decision` refuses the same way for "confidence". promote has no flag to pass a field, and `edit {"fields":{"severity":"low"}}` on the source refuses too, because the sprint readme declares no fields. Workaround: `add --kind K --title T --severity|--confidence V --text body -` in the target, then `close <src> promoted --text reason -` with a **Promoted to:** line (2+ calls per entry; loses the file and link moves of promote). Two related costs: a source filed today collides on the repo-wide key, and the error comes only after the add; an older adr that cites the source key shows as suspect in `box adr check` ("rests on [[old-key]], which was promoted"), repointed by hand in 17279b58b. Suggestion: promote takes the target type required fields (--severity V, --confidence V) like add, and rewrites inbound [[links]]. Sent to the Box v2 session (codescout-1d) by notice.

## Evidence (auto)

- row 564516 · call:box knowledge/adr/add · - · 2026-12-08 21:44:17.352 · exit code 2: the new entry docs/boxes/knowledge/adr/2026-12-08-box-v2-partition-entry-types-are-named-once-a-small-core-set.md has the key "2026-12-08-box-v2-partition-entry-types-are-named-once-a-sma
- row 564511 · call:box knowledge/adr/add · - · 2026-12-08 21:44:10.753 · exit code 2: no entry kind was given, and box `knowledge/adr` declares 2 entry kinds: decision, proposal
- row 564510 · call:box knowledge/adr/add · - · 2026-12-08 21:44:10.650 · exit code 2: no entry kind was given, and box `knowledge/adr` declares 2 entry kinds: decision, proposal
- row 564509 · call:box knowledge/adr/add · - · 2026-12-08 21:44:10.550 · exit code 2: no entry kind was given, and box `knowledge/adr` declares 2 entry kinds: decision, proposal
- row 564508 · call:box knowledge/adr/add · - · 2026-12-08 21:44:10.449 · exit code 2: no entry kind was given, and box `knowledge/adr` declares 2 entry kinds: decision, proposal

## Closed

Duplicate of 2026-12-08-box-promote-cannot-set-a-field-the-target-requires-severity, filed in the same hour with the same finding.
