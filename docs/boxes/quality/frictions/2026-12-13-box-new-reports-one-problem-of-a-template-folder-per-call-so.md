---
kind: entry
status: fixing
title: box new reports one problem of a template folder per call, so a new template takes a call per problem
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-17
tool: box new
---

**What happened (2026-12-13, session 38ed83f7):** `codescout box new <folder> system/recipes --title "System recipes"` on a readme copied from a collection refused three times in a row, each time with one problem: first "`kind` is not allowed in a template", then (after `kind` and `title` were removed) "`summary` is required". Each refusal is clear, but it names only the first problem it meets.

**Cost:** three calls where one would do.

**Already fixed (verified 2026-12-17):** commit 322d03b6e of 2026-12-15, `fix(box): report template header problems together`, in `templates::parse`. Reproduced with the installed binary on a template readme that holds `kind`, `title`, `lifetime` and no `summary`: one refusal named `kind`, `title` not allowed | `summary` required | the three missing schema keys. Not yet re-measured with scripts/friction-probe.py.

**Wanted:** the refusal lists every problem of the template at once (the not-allowed keys and the missing required ones), as `check` lists all its findings.

## Now

Triage 2026-12-18: fixed in HEAD by 322d03b6e (reproduced: one call lists every problem of the template readme). Waits on a friction-probe re-measurement for fixed-verified.
