---
kind: entry
status: in-force
title: 'Friction Measurement: One claim that did NOT reproduce'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

An analysis pass reported an uncatalogued error family `"another codescout instance is writing
to this project"` from concurrent subagent dispatch. **Zero rows match it**; a wider
instance/locked/concurrent sweep returns only the IL-3 families. Do not hunt for it. The real
unclassified head was the worktree/activate write block (22 hits); it now has its own family, `worktree_activate_required` in `ERR_FAMILIES` (bug `2026-08-20-largest-unclassified-error-is-the-worktree-activate-write-block.md`, fixed).

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]
