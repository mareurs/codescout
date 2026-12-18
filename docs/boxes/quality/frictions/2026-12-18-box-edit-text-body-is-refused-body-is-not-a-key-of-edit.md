---
kind: entry
status: duplicate
title: box edit --text body - is refused ("body is not a key of edit") while add takes it, so replacing a whole body needs --old with the full old text
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-18
tool: box edit
---

## Evidence (auto)

- row 649934 · call:box runtime/residuals/edit · - · 2026-12-18 15:08:35.813 · exit code 2: `body` is not a key of `edit`; the keys are: old, new (the body), or title, fields, status (the frontmatter)
- row 649776 · call:box quality/bugs/block · - · 2026-12-18 15:04:09.527 · exit code 2: box quality/bugs has no verb "block"; its verbs: import, provenance; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, timeli
- row 649774 · call:box bugs/bugs/block · - · 2026-12-18 15:04:07.406 · exit code 2: no collection "bugs/bugs" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them

## Closed

One case of FR-19 (2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals): box verbs do not share one vocabulary. The case is listed there and its count is in the FR-19 query; a fix and its re-measure go through FR-19.
