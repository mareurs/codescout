---
kind: entry
status: dropped
title: 'Friction Measurement: One claim that did NOT reproduce'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

An analysis pass reported an uncatalogued error family `"another codescout instance is writing
to this project"` from concurrent subagent dispatch. **Zero rows match it**; a wider
instance/locked/concurrent sweep returns only the IL-3 families. Do not hunt for it. The real
unclassified head was the worktree/activate write block (22 hits); it now has its own family, `worktree_activate_required` in `ERR_FAMILIES` (bug `2026-08-20-largest-unclassified-error-is-the-worktree-activate-write-block.md`, fixed).

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

## Closed

Archived 2026-12-14 at the operator's word. A single claim from the 2026-08-20 session that did not reproduce; it belongs to the TU-7 story kept in 2026-11-25-t-25-il-3-refusals-are-42-of-all-tool-errors-and-the-error of codescout/tool-usage-patterns.
