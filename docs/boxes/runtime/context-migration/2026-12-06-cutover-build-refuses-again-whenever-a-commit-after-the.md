---
kind: entry
status: open
title: cutover build refuses again whenever a commit after the export writes a bare id or makes a duplicate key unique
created: 2026-12-06
entry_kind: lesson
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
status_since: 2026-12-06
---

**What happened:** After the O2 exports, `cutover build` refused three times in codescout and once in claude-plugins with "the export is not committed: N files would change". None was a broken export: a roadmap paragraph naming another repository's `F-66`, the text of the bug that describes the defect, a peer's new entry with a bare `OB-1`, and a `key-space.toml` exclusion that left one key holder alone so a README link became rewritable.

**Lesson:** Run `cutover build` at once after the export commit; a later refusal comes from a later commit. Read the plan's `## Rewrites` before deciding: if the rewrite is wrong, put the id in inline code; if it is right, export and commit. The gate disappears with the cutover tool (E8-6).
