---
kind: entry
status: fixed
title: A memory write takes its semantic anchors from the index of another repository with the same project name
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> fixed codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
severity: low
status_since: 2026-12-27
---

Read in the source 2026-12-27, not reproduced. `find_semantic_anchors` (`src/tools/memory/mod.rs`) searches the code index under the project's name and stores the hit paths as anchors. It does not ask who owns that index (`retrieval::index_owner::other_owner`), so in a second repository with the same `[project] name`, or for a member whose id another workspace has indexed, the anchors are paths of the other repository.

The search, the activation status, the onboarding probe and `codescout index --status` ask it since the fix of [[2026-12-27-a-search-by-a-workspace-member-s-id-reads-the-chunks-of]].

**Fix idea:** the anchor search goes through the `CodeChunkSearch` seam, which has no access to the owner records. Add the check to that seam (`RetrievalClient::other_index_owner` holds the rule), and file the memory without anchors when another repository owns the name.

## Closed

Fixed in `fed2ae182` (patch-id `2b94d477b9311dd142ede1a6b721556b351ffd44`), merged to `experiments` by fast-forward; installed with the release of `c182a8295`.

`CodeChunkSearch::other_index_owner` answers who holds the index, and `find_semantic_anchors` asks it before the search, with the directory of the project that the call names (the root's directory is wrong for a member with its own index). When another repository holds the index, the memory is filed without anchors and the warning names the owner.

Checked: two new tests in `semantic_search_wiring_tests.rs`. Without the owner check the first one fails; with the root's directory in place of the member's the second one fails. 973 tests of the touched areas pass on the merged tip; clippy is clean with `local-embed` and with `--no-default-features`. Checked live on the installed `c182a8295` with Qdrant: two repositories with one `[project] name`, only the first indexed. The same memory text got the anchor `src/invoice_rounding.py` in the first, and no anchor plus the warning that names the owner in the second.

A memory filed before the fix keeps its wrong anchors until its topic is written again. A member with no index of its own still gets no anchors: this search does not fall back to the index of the workspace root.
