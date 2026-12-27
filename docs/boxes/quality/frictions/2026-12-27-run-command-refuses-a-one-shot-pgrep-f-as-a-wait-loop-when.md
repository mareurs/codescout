---
kind: entry
status: inbox
title: run_command refuses a one-shot pgrep -f as a wait loop when the same command has an unrelated for or while-read loop
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: low
status_since: 2026-12-27
---

**What happens:** a read-only command with `for r in a b; do git -C $r status; done`, a `... | while read f; do ...; done` over a file list, and after both a single `pgrep -af "<name>"` is refused: "`pgrep -af` inside a wait loop never ends". The `pgrep` is in no loop and in no loop condition.

**Seen:** 2026-12-27, build 95cede0bf. Cost: one turn, the whole call was refused.

**Proposal:** refuse only when the `pgrep` is in the condition or the body of an `until`/`while` loop, not when a loop is elsewhere in the command.
