---
kind: entry
status: inbox
title: rustfmt on src/main.rs can reformat peers' module files; no per-file formatter was at hand, so a git status check followed
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:d3ccfbaf-052e-486b-b7ba-85efdd13a9ab'
session: d3ccfbaf-052e-486b-b7ba-85efdd13a9ab
severity: low
status_since: 2026-11-23
tool: run_command
---

## Evidence (auto)

- row 425221 · edit_code · write_blocked_read_only · 2026-11-23 09:43:54.355 · File writes are disabled: the active project is <project> and it was activated read-only. To write somewhere else without disturbing it, pass workspace='<absolute path of the 
- row 425216 · edit_code · write_blocked_read_only · 2026-11-23 09:43:40.996 · File writes are disabled: the active project is <project> and it was activated read-only. To write somewhere else without disturbing it, pass workspace='<absolute path of the 
- row 425210 · read_file · il1_read_overlaps_symbol · 2026-11-23 09:43:20.404 · source range overlaps named symbol(s): 'rewrite_trailing_help', 'takes_a_value_next', 'tests/cmd' — hint: Use symbols(name='rewrite_trailing_help', include_body=true) to read the body directly. Pass f
- row 425099 · call:doc · unknown_enum_value · 2026-11-23 09:38:14.893 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis
