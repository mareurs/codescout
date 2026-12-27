---
kind: entry
status: open
title: A memory write takes its semantic anchors from the index of another repository with the same project name
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Read in the source 2026-12-27, not reproduced. `find_semantic_anchors` (`src/tools/memory/mod.rs`) searches the code index under the project's name and stores the hit paths as anchors. It does not ask who owns that index (`retrieval::index_owner::other_owner`), so in a second repository with the same `[project] name`, or for a member whose id another workspace has indexed, the anchors are paths of the other repository.

The search, the activation status, the onboarding probe and `codescout index --status` ask it since the fix of [[2026-12-27-a-search-by-a-workspace-member-s-id-reads-the-chunks-of]].

**Fix idea:** the anchor search goes through the `CodeChunkSearch` seam, which has no access to the owner records. Add the check to that seam (`RetrievalClient::other_index_owner` holds the rule), and file the memory without anchors when another repository owns the name.
