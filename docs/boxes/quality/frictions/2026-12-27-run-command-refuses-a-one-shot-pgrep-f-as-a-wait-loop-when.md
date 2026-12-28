---
kind: entry
status: fixed-verified
title: run_command refuses a one-shot pgrep -f as a wait loop when the same command has an unrelated for or while-read loop
closed: 2026-12-28
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
- '2026-12-28 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

**What happens:** a read-only command with `for r in a b; do git -C $r status; done`, a `... | while read f; do ...; done` over a file list, and after both a single `pgrep -af "<name>"` is refused: "`pgrep -af` inside a wait loop never ends". The `pgrep` is in no loop and in no loop condition.

**Seen:** 2026-12-27, build 95cede0bf. Cost: one turn, the whole call was refused.

**Proposal:** refuse only when the `pgrep` is in the condition or the body of an `until`/`while` loop, not when a loop is elsewhere in the command.

**Fix merged (`a4a6e4375`, not yet installed):** `self_matching_pgrep_loop` now walks the `tree-sitter-bash` AST (tracking `while_statement` ancestry, inline/stacked redirects, and bounded `sh`/`bash`/`dash`/`zsh -c` + `eval` recursion) with a UTF-8-safe lexical fallback when `tree-sitter` reports parse errors. Ready to verify and close `fixed-verified` once installed.

## Closed

Verified live on installed binary 6bff2da3e (includes merge a4a6e4375): one-shot `pgrep -af` after `for` and `while read` loops ran with exit 0, while `while pgrep -f ...; do sleep 1; done` was still refused with the wait-loop error.
