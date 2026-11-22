---
kind: entry
status: inbox
title: a write to the main checkout is refused with 'git worktrees detected but workspace(action=activate) has not been called' although the main checkout is the home project, and activate answers 'Already the active home project; nothing changed' without lifting the block
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
session: e15cfd75-25a3-45d1-a567-17b50775b833
severity: low
status_since: 2026-11-22
tool: edit_file
---

## Evidence (auto)

- row 412920 · edit_file · il2_structural_edit · 2026-11-22 16:01:37.265 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol — 
- row 412902 · edit_file · worktree_activate_required · 2026-11-22 16:01:24.498 · Write blocked: git worktrees detected but workspace(action='activate') has not been called. Worktrees: [<path>, <path>
- row 412890 · read_file · il1_read_overlaps_symbol · 2026-11-22 16:00:56.223 · source range overlaps named symbol(s): 'headings_outside', 'keep_whole', 'check_whole' and 12 more — hint: Use symbols(name='headings_outside', include_body=true) to read the body directly. Pass force
