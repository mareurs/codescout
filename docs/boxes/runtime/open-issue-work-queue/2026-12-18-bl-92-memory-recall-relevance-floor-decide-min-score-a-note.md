---
kind: entry
status: dropped
title: 'BL-92: memory recall relevance floor: decide min_score, a note, or wontfix'
closed: 2026-12-29
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-29 open -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Phase:** 3. **Bug:** [[2026-11-22-four-response-shape-defects-re-checked-from-albert-s-batch]]

**Next:** Decide: a caller-set `min_score` (default off), a no-confident-match note (gap < 0.03 and top < 0.40), or wontfix; then mark items 1, 3 and 4 done and close or retitle.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: Items 1, 3, 4 fixed (02a1cdd48, 5f81a5cd1, a926c0218 with `LIST_IN_FULL_UP_TO` at src/tools/memory/mod.rs:248, 830137b4c), item 2 part 303e34718; `min_score` does not exist in src/tools/memory.

## Closed

Nothing to decide now: the bug is closed fixed for its three code defects, and the relevance floor is deferred on purpose since 2026-11-19, because no fixed floor separates relevant hits from others ([[2026-11-22-four-response-shape-defects-re-checked-from-albert-s-batch]]).
