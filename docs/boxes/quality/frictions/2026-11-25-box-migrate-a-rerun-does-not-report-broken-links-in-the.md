---
kind: entry
status: inbox
title: 'box migrate: a rerun does not report broken links in the files it already moved'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

A rerun of box migrate folds late entries and rewrites old collection keys, but it names no link that stays broken in a file moved by an earlier run. The operator finds them only by reading the moved files or by running box check.
