---
kind: entry
status: inbox
title: box new reports one problem of a template folder per call, so a new template takes a call per problem
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-13
tool: box new
---

**What happened (2026-12-13, session 38ed83f7):** `codescout box new <folder> system/recipes --title "System recipes"` on a readme copied from a collection refused three times in a row, each time with one problem: first "`kind` is not allowed in a template", then (after `kind` and `title` were removed) "`summary` is required". Each refusal is clear, but it names only the first problem it meets.

**Cost:** three calls where one would do.

**Wanted:** the refusal lists every problem of the template at once (the not-allowed keys and the missing required ones), as `check` lists all its findings.
