---
kind: entry
status: wontfix
title: a transient mutation test in the shared checkout reaches a peer's gate build, and a hung test stalls it
closed: 2026-12-20
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:4d587796-97c7-4017-a03b-fa6004d082db'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 4d587796-97c7-4017-a03b-fa6004d082db
severity: low
status_since: 2026-12-20
tool: run_command
---

## Evidence (auto)

- row 469540 · call:box bugs/provenance · - · 2026-11-26 16:11:05.333 · exit code 2: NOT DONE — give an entry key and one or more commits: codescout box quality/bugs provenance <entry-key> <sha>... [--branch B] [--replace]

## Closed

No ask and no sighting: the body holds one unrelated auto-evidence row. The remedy exists: scripts/mutation-probe.sh isolates the run in a pooled worktree (`--shared` only for subjects of the shared checkout) and docs/conventions/testing-discipline.md:158 forbids a hand-rolled mutation in the shared checkout. Re-open with the sighting: the command, the peer gate it reached, the log.
