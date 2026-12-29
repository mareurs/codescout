---
kind: entry
status: dropped
title: 'BL-91: edit_file stale match: decide the near-miss auto-apply'
closed: 2026-12-29
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-29 open -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Phase:** 3. **Bug:** [[2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8]]

**Next:** Decide: wontfix the near-miss auto-apply (the entry recommends it), then re-run the four scripts to confirm a batch rate near 1%.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: The batch whitespace part is fixed (merge 6c372e063, src/tools/edit_file/mod.rs); what is left is the owner decision on auto-apply at ratio >= 0.95.

## Closed

The operator's decision, given through a delegate on 2026-12-29: do not build the near-miss auto-apply. About 27 rows in 30 days (0.16% of the edit_file calls) would gain one round trip, and a wrong write would not be seen. The refusal already names the differing characters. Left in [[2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8]]: the re-run of the four scripts.
