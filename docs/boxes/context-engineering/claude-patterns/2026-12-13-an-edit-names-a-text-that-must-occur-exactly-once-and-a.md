---
kind: entry
status: open
title: An edit names a text that must occur exactly once, and a batch of edits applies all or nothing
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/edit_version
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** "Each old_text must occur exactly once in the document as it stands when that edit is applied: include enough surrounding text to make it unique." "if any edit cannot be applied, nothing is published." "A JSON file must still parse after the edits, or nothing is published."

**Pattern:** a unique anchor and an atomic batch, then a format check on the result before it is kept.

**codescout:** has for the anchor and the batch: the `edit_file` schema says "edits[] applied atomically". A parse check of JSON or TOML after an `edit_file` is unverified.
