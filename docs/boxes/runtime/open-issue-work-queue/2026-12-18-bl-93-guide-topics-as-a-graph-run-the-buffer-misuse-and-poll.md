---
kind: entry
status: dropped
title: 'BL-93: guide topics as a graph: run the buffer-misuse and poll re-checks, then decide'
closed: 2026-12-18
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 open -> dropped codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]]

**Next:** Run `scripts/measure_buffer_misuse.py` and the poll re-check and record the verdict; the owner decides the subagent-delivery lever and whether to close the atomic-node premise.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: Shipped on experiments: f34fbc8b3, 281ff16b3, bbbda3868, 978d898e2; later commits 6a9bf7afb and 5825eec4a moved guide text into segments, so the entry's file references predate them.

## Closed

Duplicate of [[2026-11-26-bl-53-guide-topics-are-atomic-nodes-in-an-unmodelled-graph:BL-53]], the open entry for the same bug; the 2026-12-18 triage evidence above stays readable here.
