---
kind: entry
status: open
title: the inbound-citation list of a move has no class, so an immutable document can be repointed
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
unverified: not reproduced on HEAD at filing; taken from the friction
anchors:
- src/librarian/tracker_migration/inventory.rs sha256:7f0728be9b82dd8a6383a9701bf51b0c3c5bfbcd386be4c08e369484e5218b1b
---

**From friction:** 2026-12-17-the-inbound-citation-list-of-a-move-has-no-class-and-the

## Summary
`inbound_path_citations` of `doc(move)` mixes live documents, audit logs (`.codescout/audit/*.jsonl`), recorded eval data, archived issues and eval preregistrations, with no class. The agent writes an exclusion list by hand and may edit an immutable document.

## Symptom
The `PathHit.frozen` flag (inventory.rs) is documented as "the file is frozen (`CLAUDE.md`, a memory); nothing edits it". In the inventories it was true for manual pages, archived issues and a research report, and false for live trackers. Nothing marks an eval preregistration as immutable: a helper repointed links in three preregistration documents. No document says whether that is acceptable.

## Reproduction
Run `doc(move)` on a file cited by a preregistration, an audit log and a live tracker; compare the `frozen` values. Not reproduced on HEAD at filing.

## Root cause
`PathHit.frozen` is a single boolean with a narrow rule; there is no declared class per citing file.

## Evidence
Reporter's commit repointed the preregistrations.

## Fix
One declared class per citing file (live, archive, recorded data, immutable), read from the file or its folder, and one rule per class.

## Tests added
None.

## Resume
Define the classes and where they are declared.
