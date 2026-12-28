---
kind: entry
status: fixed-verified
title: box find --meaning in a linked worktree answers with 4 to 43 KB of text hits for the longest word; the main checkout's index answers the same query in 1.5 KB
closed: 2026-12-28
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
- '2026-12-28 inbox -> fixed-verified codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
session: f107b58b-4936-41db-8729-b751fdff8f1e
severity: low
status_since: 2026-12-28
tool: box
---

No detail given.

**Measured 2026-12-28**, four queries over every box, from a linked worktree against `--project <main checkout>`: 9.3 / 42.7 / 4.0 / 20.8 KB against 1.5 / 1.4 / 1.5 / 1.5 KB. The fallback searches the longest word as text and prints every hit.
**Why it matters more now:** the "Decision Conflicts" line of `CLAUDE.md` names `box find --meaning`, and most work happens in linked worktrees. The line says to add `--project`; an agent that forgets it pays for the list.
**Fix to weigh:** ask the index of the main checkout and say so in one note (entries that only the worktree holds are then missing), or cap the text hits. The fallback itself is a decision of `docs/superpowers/specs/2026-12-14-box-find-meaning-over-every-box-design.md`.

## Closed

dc279b303, checked with the installed 68421008c: from a linked worktree 1276 and 1312 bytes, the semantic index of the main checkout answers and a note says so.
