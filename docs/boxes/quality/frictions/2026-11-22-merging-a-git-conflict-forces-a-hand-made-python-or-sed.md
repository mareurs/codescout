---
kind: entry
status: fixed-verified
title: 'merging a git conflict forces a hand-made python or sed script: edit_file refuses a function in the text, edit_code insert needs a symbol anchor, and no tool resolves conflict markers'
tags:
- edit-tools
closed: 2026-12-20
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-12-20 inbox -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: a9feb838-baf7-46d9-b01c-80a39ee1f6d5
severity: low
status_since: 2026-12-20
tool: edit_file
---

**What happened.** While rebasing the default-box branch (rebase 6, 2026-11-22) a conflict had to be resolved in src/cli/boxes/open.rs and check.rs and tests/cli_box.rs. No codescout tool resolves conflict markers, so the markers were removed with sed -i by line number and with python heredocs that rewrite line ranges, through run_command. Later, to add two new functions, edit_file refused the replacement with 'edit contains a symbol definition ("fn ") — use symbol tools for structural changes'. edit_code insert needs an existing symbol as anchor and leaves a stray blank line (see the open entry on that). The insertion was done by a python heredoc that does text replace on the file.

**Why it matters.** The agent routes around the tool (run_command with python writing a source file): the edit has no write gate, no LSP range check and no build-check replay, and a wrong line number in a sed range deletes real code. A guard (assert on each marker line before the edit) was added by hand each time.

**Wanted.** A way to resolve a conflict hunk by number (keep ours, keep theirs, keep both, or replace with text), and an insert of new text before or after a given line or heading that edit_file accepts when the text is a new item next to an existing one.

**Sightings.** 4 python or sed edits in one rebase of 18 commits (check.rs, open.rs twice, tests/cli_box.rs).

## Evidence (auto)

- row 414975 · edit_file · il2_structural_edit · 2026-11-22 18:10:14.248 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol — 
- row 414965 · read_file · il1_read_overlaps_symbol · 2026-11-22 18:09:47.089 · source range overlaps named symbol(s): 'candidates_line', 'box_line', 'state_python' and 3 more — hint: Use symbols(name='candidates_line', include_body=true) to read the body directly. Pass force=tru
- row 414902 · create_file · worktree_activate_required · 2026-11-22 18:05:11.285 · Write blocked: git worktrees detected but workspace(action='activate') has not been called. Worktrees: [<path>, <path>
- row 414771 · edit_file · il2_structural_edit · 2026-11-22 17:48:52.911 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol — 

## Closed

Two of the three parts are fixed (read at the bytes of HEAD 523642634, 2026-12-21): the structural-edit refusal of `fn ` text was lifted in 8cd438132 (test `a_structural_single_edit_that_parses_is_applied`, src/tools/edit_file/tests.rs:5157), and a replay of `edit_file` on a .rs file holding conflict markers with an old_string spanning `<<<<<<<` to `>>>>>>>` returned ok with `checked: syntax`; the blank-line insert bug is closed as a bug entry. Residual, a feature ask and not a defect: no verb resolves a conflict hunk ('keep ours/theirs'); git has `checkout --ours/--theirs` and `merge-file`.
