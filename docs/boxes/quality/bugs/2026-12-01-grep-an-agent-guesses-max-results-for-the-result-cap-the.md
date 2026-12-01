---
kind: entry
status: open
title: 'grep: an agent guesses max_results for the result cap; the declared parameter is limit, and max_results is an internal OutputGuard field'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:anonymous'
status_since: 2026-12-01
anchors:
- src/tools/grep.rs sha256:cbc61f373edd988cfa95a50cd8faaabd14fb13f7aeed2c246b0613618bd4f30b
---

Sections: **Summary** (what is broken, who is affected), **Symptom** (verbatim), **Reproduction** (steps and `git rev-parse HEAD`), **Root cause** (`path:line`, and what measured it), **Evidence** (quoted, with its source), **Fix**, **Tests added** (`path:line`, or why none), **Resume** (the next action).
