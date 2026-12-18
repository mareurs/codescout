---
kind: entry
status: fixed-verified
title: edit_file markdown edit with heading ^ and an empty old_string reports ok and writes a newline
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 45436b46-5cf4-42a6-a1e6-8f339fab7786
severity: low
status_since: 2026-12-18
tool: edit_file
---

## Fix (2026-12-17)

Fixed on branch `fix/friction-wave-1`, commit 179ee1d18, merged into experiments at f4838ecca. `plan_scoped_edit` refuses an empty `old_string` ("old_string must not be empty"). Tests: `scoped_edit_refuses_an_empty_old_string_in_an_empty_preamble` and `scoped_edit_names_the_empty_old_string_not_ambiguity_in_a_named_section`. Not yet re-measured with scripts/friction-probe.py.

## Evidence (auto)

- row 622357 · edit_file · edit_stale_match · 2026-12-17 05:16:47.559 · edit[1]: old_string not found in <path> Nearest content at lines 60-62: - A character-level score needs `similar` 
- row 622270 · edit_file · - · 2026-12-17 05:13:26.160 · heading, action and heading-addressed edits[] apply to markdown files only — hint: For non-markdown files use old_string/new_string, insert, or replace_all.
- row 622217 · edit_file · edit_stale_match · 2026-12-17 05:10:15.368 · edit[0]: old_string not found in <path> Nearest content at lines 217-220: tiers[(cls[0], tier)] += 1 tiers[("all", tier)] += 1
- row 622171 · edit_file · edit_stale_match · 2026-12-17 05:03:27.825 · edit[0]: old_string not found in <path> — hint: Batch aborted — no changes written. Copy the actual bytes shown (o

## Closed

Replayed 2026-12-18 through the MCP server (reconnected, installed binary): edit_file action=edit with heading "^" and old_string "" on a markdown file answers `old_string must not be empty` with the hint to use insert_after, replace or insert: "prepend". The file is not changed.
