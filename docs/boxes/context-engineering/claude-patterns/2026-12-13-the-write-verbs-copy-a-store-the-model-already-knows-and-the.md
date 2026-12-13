---
kind: entry
status: open
title: The write verbs copy a store the model already knows, and the description states only the differences
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/db_write
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** "set writes the whole document, replacing what was there. merge writes the given fields into the document, creating it if needed. update merges and fails if the document does not exist. To remove a field, write it as {\"__delete__\": true}".

**Pattern:** known by name: the set/merge/update/delete verbs of Firestore. The model brings the semantics; the text spends bytes only on the delete sentinel and the version rule.

**codescout:** has as a rule: IRON LAW 7 in `CLAUDE.md` ("Name the pattern a modern model knows … then state only where codescout differs").
