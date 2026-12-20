---
kind: entry
status: fixing
title: memory edit of one section re-hashes every anchor of the topic, so a one-line text fix marks the topic as reviewed against code files nobody read
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:c60ceba3-b84a-4c09-910e-e4586f9cb0ae'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (7f4956590)'
session: c60ceba3-b84a-4c09-910e-e4586f9cb0ae
severity: low
status_since: 2026-12-20
tool: memory
---

No detail given.

## Now

Fixed on branch `fix/triage-wave-a-b` in commit `7f4956590`: `SectionChange::touched_text` scopes `update_anchors_on_section_write` so `memory edit` only re-hashes anchors cited in `old_string`/`new_string` (and `memory add` only those in the appended text), leaving untouched anchors stale until explicitly reviewed. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
