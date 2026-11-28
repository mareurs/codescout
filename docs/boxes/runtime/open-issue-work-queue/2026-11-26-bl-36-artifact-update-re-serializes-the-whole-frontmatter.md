---
kind: entry
status: done-archived
title: 'BL-36: artifact(update) re-serializes the whole frontmatter block on a single-field patch'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-36
**Task:** artifact(update) re-serializes the whole frontmatter block on a single-field patch, so the mandated archive step reformats hand-authored YAML
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-artifact-update-reserializes-frontmatter-on-a-field-patch]]
**Next:** Done, archived. Renamed update_in_place -> rewrite_frontmatter_normalizing (the name inversion was the cause); generalized replace_id_line -> replace_scalar_line(doc,key,value); added replace_body for the mirror half; all three branches in update.rs now try the splice first via try_preserving_frontmatter_patch and fall back only when a splice cannot express the change. The patch.body branch was a THIRD site the proposal had not counted — found by writing a test instead of a sentence, which is this bug's own lesson applied to itself. Two hazards the id-only ancestor could not reach (apostrophe corrupting the block, newline value) mutation-verified. Gate: 3965 tests, clippy, fmt.

### BL-36 — artifact(update) re-serializes the whole frontmatter block on a single-field patch
**done** — [[2026-11-26-bl-34-repairing-a-frontmatter-id-re-serializes-the-whole:BL-34]]'s mechanism, firing at the mandated archive step.
