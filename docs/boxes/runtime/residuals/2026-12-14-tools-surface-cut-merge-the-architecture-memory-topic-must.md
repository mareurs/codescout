---
kind: entry
status: done
title: 'tools-surface-cut merge: the architecture memory topic must drop to 14 core tools and RETIRED_CALLS gains call_graph'
closed: 2026-12-14
created: 2026-12-14
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-14 open created codescout:15721fe0-92fe-4907-bf69-2f4f57711150'
- '2026-12-14 open -> done codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
source: stef session sync 2026-12-14; ask_session albert:2379871 at 01:07 UTC
status_since: 2026-12-14
---

Open after the sync of 2026-12-14 (stef). Branch tools-surface-cut (A-57 steps 1-5, 10 commits ahead of experiments, not merged, not pushed; the operator decides when) removes call_graph from the registry: src/server.rs on the branch registers 14 core tools, and call_graph joins RETIRED_CALLS in src/prompts/retired_names.rs (commit 021cdd971). The memory topic architecture was fixed at 53ad605c3 to say 15 core tools; it is correct for experiments today and wrong the moment the branch lands.

What closes it, in the same change as the merge: (1) in .codescout/memories/architecture.md, Tool Registry / Count: 15 becomes 14 and call_graph leaves the list; (2) run memory reviewed architecture after the merge and commit the anchors and metadata files with it; (3) grep the repo for the text 15 core tools and the call form call_graph in memories and guides that the branch did not touch.

Verified 2026-12-14: branch registry read with git show tools-surface-cut:src/server.rs; albert:2379871 reports the gate green after 021cdd971 (its own log read, not re-run by stef); the gate does not cover the heavy Python suites, server-stack or local-embed tests.

## Closed

architecture.md says 14 core tools and no CallGraph; memory reviewed architecture re-hashed the anchors (2554dbef4). No other memory or guide holds "15 core tools" or a call_graph call form.
