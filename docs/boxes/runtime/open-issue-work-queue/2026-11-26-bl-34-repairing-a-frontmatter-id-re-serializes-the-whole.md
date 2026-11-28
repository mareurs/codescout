---
kind: entry
status: done-archived
title: 'BL-34: repairing a frontmatter id re-serializes the whole block'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-34
**Task:** repairing a frontmatter id re-serializes the whole block, reformatting hand-authored YAML and expanding {Placeholder} values
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-16-frontmatter-id-repair-reserializes-the-whole-block]]
**Next:** Done — 858f22ec (experiments), archived. frontmatter::replace_id_line splices the ^id: line; mv::repair_frontmatter_id reads through the parser, writes through the splice, and declines rather than falling back to a whole-block rewrite. Verified live against the eduplanner-ui regression corpus: 26 files, 26 insertions, 26 deletions — every hunk @@ -2 +2 @@, both {YYYY-MM-DD} templates byte-identical outside the id line. Was 402+/370−.

### BL-34 — repairing a frontmatter id re-serializes the whole block
**done**
