---
kind: entry
status: inbox
title: 'box commands refuse a repository under the session scratchpad: the system temp dir guard'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box new
---

A clone of claude-plugins in the session scratchpad (the folder under the cc-tmp cache that the session names for temporary files) made box new refuse: 'refusing to write an artifact rooted under the system temp dir into the shared persistent catalog'. The session is told to put temporary files in that scratchpad, so an experiment repository there cannot use box verbs. Moving the clone to a folder under ~/work/claude fixed it. The text could say which places are accepted.
