---
kind: entry
status: inbox
title: Throwaway live check of the note verb
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: run_command
---

Live run during plan A task 2; reverted right after.

## Evidence (auto)

- row 387744 · read_file · il1_read_overlaps_symbol · 2026-11-21 08:45:02.131 · source range overlaps named symbol(s): 'rows', 'heading_of', 'body' — hint: Use symbols(name='rows', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 387737 · run_command · il3_pipe_to_trimmer · 2026-11-21 08:44:48.786 · IL3 violation — piped `python3 -m pytest tests/test_box_frictions_schema.py -q 2>&1 | tail -6` to a log-trimmer, and the capture cannot be spliced into this command. BLOCKED. A foreground pipe keeps t
- row 387408 · edit_file · worktree_activate_required · 2026-11-21 08:31:51.509 · Write blocked: git worktrees detected but workspace(action='activate') has not been called. Worktrees: [<path>, <path>
