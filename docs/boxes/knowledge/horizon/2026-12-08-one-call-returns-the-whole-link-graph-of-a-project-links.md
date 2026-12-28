---
kind: entry
status: open
title: One call returns the whole link graph of a project, links written as a file path included
created: 2026-12-08
entry_kind: idea
log:
- '2026-12-08 open created codescout:a5baab69-e96d-4cdb-b679-3224f6db3d4e'
source: external consumer session a5baab69 for the operator, 2026-12-09
status_since: 2026-12-08
when: next
---

**Asked by:** the operator, for consumer's project page: a graph view of decisions, designs, ideas and plans with the live session on each, drawn from the documents without a model.

**What exists today (checked 2026-12-09):** the derived index holds typed links (`edge`: `rests_on`, `supersedes`, `waiting_on`, plain citations and more). `doc graph` walks from one key, depth 1 to 3; `doc get` with `include_links` gives one document's links; `librarian link_scan` reports findings, not edges. At that date the index held 196 resolved links in external consumer and 5534 in codescout.

**What is missing:**
1. One read-only call for a project that returns every node (key, entry kind, status, title, path) and every edge (source, target, relation) as JSON. A filter by entry kind or status would keep a large project small. Without it a viewer makes one call per document, or reads `.codescout/derived.db` and breaks when the schema changes.
2. A `**Spec:**` or `**Rests on:**` value written as a backticked file path makes no edge. Example in external consumer: the plan `2026-12-08-plan-investigate-a-session-from-the-page-session` names its spec that way and has no edge at all; 3 such links in consumer's boxes that day. A markdown link to another document makes no edge either (external consumer `docs/superpowers/plans/2026-12-03-consumer-claude-code-terminal.md`: it links its spec that way and has 0 edges).

**Would show it wrong:** external consumer builds the graph view from per-document calls fast enough, or the operator drops the view.

## Now

Partly built, read on 2026-12-28. `codescout box graph --json` returns nodes (key, title, kind, status, collection) and typed edges in one call. Two gaps to point 1: only entries with a typed edge are nodes, and the answer of this repository says `truncated: true` (111 nodes, 145 edges). Point 2, a relation written as a file path, was not checked again.
