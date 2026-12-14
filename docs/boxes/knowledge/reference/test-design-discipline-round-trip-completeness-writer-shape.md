---
kind: entry
status: dropped
title: 'Test-Design Discipline: Round-trip completeness (writer shape ↔ reader surfacing)'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

For any writer/reader pair, every distinct shape the WRITER can emit must be reachable and
correctly surfaced by the READER — test the writer's whole shape-space, not just its
happy-path output. Stage-2: the writer produced id-keyed `dst_ref` for non-tracker targets,
but the reader gated the whole block on slug-present, so id-keyed backlinks were invisible;
both tests shared the incidental precondition "target has a slug," masking it. Watch for
shared incidental preconditions between writer and reader tests.

**Part of:** [[test-design-discipline-review-lenses]]

## Closed

Archived 2026-12-14 at the operator's word; the sections EXECUTED is not TESTED and indeterminate are kept as their own entries. The examples of this section come from the old catalog (2026-07-17): dst_ref is no longer in src, resolve_cite_ref still is. The ideas are not written in docs/conventions or knowledge/laws under these terms (searched 2026-12-14); that docs/conventions/testing-discipline.md covers some of them in other words was estimated by term counts, not read line by line.
