---
kind: entry
status: open
title: The desktop memory store holds 13 points of topics that are no longer on disk, and indexing does not remove them
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-28
---

**What:** on the desktop, `codescout index --verify` reports `memories: on_disk 1, in_store 14, orphan_count 13`. The numbers were the same before the index run of 2026-12-28 and after it (index at 9d10b9c4, chunk `orphan_count` 0), so that run did not remove memory points. By the verify hint, a memory recall can still return these old texts.

**The 13 topics:**
- Deleted in 1e236ff15 (2026-12-21, topics migrated to `memories/core`): architecture, conventions, development-commands, domain-glossary, gotchas, project-overview.
- Deleted in e9755abaa (2026-11-27): worktree-merge-catalog-reconciliation.
- No committed deletion found under `.codescout/memories/`: research/setup-ab-enospc-20261106, research/setup-ab-eval-task-claude-md-loading-20261104, research/setup-ab-fresh-pool-20261105, research/setup-ab-fresh-prescreen-20261105, research/setup-ab-fresh-v2-cs-analysis-20261111, research/setup-ab-fresh-v2-cs-results-20261110. Not checked: whether a box entry holds the content of these six. `.codescout/memories/.history/research/` holds copies of some setup-ab topics.

**Fix, not done:** the hint names `memory(action='delete', topic=<name>)` for each topic. Check the six first.

**Not checked:** whether the laptop store has the same points, and whether a recall really returns one.

**Done when:** `codescout index --verify` shows `memories.orphan_count` 0 on the desktop.
