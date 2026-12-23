---
kind: entry
status: blocked
title: Move four field-use probes from scripts/ into the files of the entries they serve, after their verdicts
created: 2026-12-23
entry_kind: residual
log:
- '2026-12-23 blocked created codescout:64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4'
revisit_by: 2026-12-30
status_since: 2026-12-23
---

**What is left:** step 2 of `docs/superpowers/specs/2026-12-23-collection-names-its-scripts-design.md`. In one commit, move with `codescout box <collection> edit <entry> --attach <script>` and `git rm` of the old path:

- `scripts/probe_law1_field_use.py` to [[2026-12-15-a-68-remove-iron-law-1-from-the-served-slice-for-a-measured]]
- `scripts/probe_law45_field_use.py` to [[2026-12-15-a-69-remove-iron-laws-4-and-5-from-the-served-slice-for-a]]
- `scripts/probe_claude_md_pointer_use.py` to [[2026-12-14-a-63-claude-md-trim-tier-1-no-behaviour-carried-shipped-tier]]
- `scripts/probe_buffer_query_use.py` to [[2026-12-14-reading-a-buffer-trim-re-measure-the-buffer-queries-14-days]]

**Waits on:** the verdicts of those four measurements, due 2026-12-28 to 2026-12-30. Until then their entries name the old commands.

**The same commit changes the commands** in the four entries, in [[2026-12-15-handoff-2026-12-15-prompt-surface-trims-a-68-to-a-75-done]] and in the `Usage:` line of each script.

**Checked 2026-12-23:** no code calls the four scripts (`git grep` finds the entries, the handoff and the scripts themselves), and none uses `__file__`.
