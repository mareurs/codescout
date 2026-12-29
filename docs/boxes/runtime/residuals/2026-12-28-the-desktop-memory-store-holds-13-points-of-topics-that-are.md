---
kind: entry
status: done
title: The desktop memory store holds 13 points of topics that are no longer on disk, and indexing does not remove them
closed: 2026-12-29
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 open -> done codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**What:** on the desktop, `codescout index --verify` reports `memories: on_disk 1, in_store 14, orphan_count 13`. The numbers were the same before the index run of 2026-12-28 and after it (index at 9d10b9c4, chunk `orphan_count` 0), so that run did not remove memory points. By the verify hint, a memory recall can still return these old texts.

**The 13 topics:**
- Deleted in 1e236ff15 (2026-12-21, topics migrated to `memories/core`): architecture, conventions, development-commands, domain-glossary, gotchas, project-overview.
- Deleted in e9755abaa (2026-11-27): worktree-merge-catalog-reconciliation.
- No committed deletion found under `.codescout/memories/`: research/setup-ab-enospc-20261106, research/setup-ab-eval-task-claude-md-loading-20261104, research/setup-ab-fresh-pool-20261105, research/setup-ab-fresh-prescreen-20261105, research/setup-ab-fresh-v2-cs-analysis-20261111, research/setup-ab-fresh-v2-cs-results-20261110. Not checked: whether a box entry holds the content of these six. `.codescout/memories/.history/research/` holds copies of some setup-ab topics.

**Fix, not done:** the hint names `memory(action='delete', topic=<name>)` for each topic. Check the six first.

**Not checked:** whether the laptop store has the same points, and whether a recall really returns one.

**Done when:** `codescout index --verify` shows `memories.orphan_count` 0 on the desktop.

## Closed

Done 2026-12-29: `codescout index --verify` shows `on_disk 1, in_store 1, orphan_count 0` on the desktop.

- The six setup-ab topics were on no branch, only under `refs/agents`. Three hold facts that no other entry holds, so they are entries now: [[setup-a-b-the-disk-full-event-of-2026-11-06-and-the-harness]], [[setup-a-b-fresh-pool-the-first-real-builds-2026-11-04-05]], [[setup-a-b-the-task-claude-md-is-not-loaded-under-setting]]. The main facts of the other three (prescreen, cs-analysis, cs-results) are in archived entries of knowledge/reference; the count of refusals by type in cs-analysis is not kept.
- The other seven have their exact text in the git history of `experiments`.
- All 13 points were deleted with `memory(action="delete")`.
