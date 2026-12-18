---
kind: entry
status: duplicate
title: 'box edit: a body fix needs --text old and --text new, each a file or ''-''; with one stdin, two values need temp files, and an inline literal is read as a path'
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:261bdafd-1b36-4487-af3f-4bb115b415a2'
- '2026-12-18 inbox -> duplicate codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 261bdafd-1b36-4487-af3f-4bb115b415a2
severity: low
status_since: 2026-12-18
tool: box
---

No detail given.

## Closed

Triage 2026-12-18: duplicate of 2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals (FR-19, the text-form class). Inline --old T --new T works; the --text old literal refusal does not point to it, which the FR-19 plan should add.

## Now

56acc0d49: a --text file that cannot be read now names the inline flag (`--old <text>`); checked with the released binary on 2026-12-18. The FR-19 one-vocabulary work is not affected.
