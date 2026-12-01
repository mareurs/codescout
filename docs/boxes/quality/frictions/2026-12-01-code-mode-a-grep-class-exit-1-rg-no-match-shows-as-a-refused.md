---
kind: entry
status: inbox
title: 'code-mode: a grep-class exit 1 (rg, no match) shows as a refused Bash call'
tags:
- codemode
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: codemode
---

**What happened:** A `$` command whose last command is rg with no match exits 1. The script's value is right (exit 1, note), but Poll lists it under refused: "Bash refused: Exit code 1". It reads as a denial.

**Worth keeping:** Treat exit 1 from rg/grep/find/diff as an outcome, not a refusal.
