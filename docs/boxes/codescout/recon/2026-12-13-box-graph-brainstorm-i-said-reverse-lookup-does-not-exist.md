---
kind: entry
status: done
title: 'box-graph-brainstorm: I said reverse lookup does not exist; doc get links_direction=in gives it at depth 1'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** In the brainstorm on a graph in a box, I told the operator there is no reverse lookup ("who depends on X"). The code holds two read paths: `doc graph` walks outgoing edges only (`src/librarian/tools/graph.rs:67`, `derived_graph`, doc comment "outgoing only"), but `doc get` with `include_links=true, links_direction="in"` returns the incoming edges of one document at depth 1 (verified on `2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and`: 2 incoming `cites`). The verdict rested on the `graph` action's help text, not on a search for the behaviour, which is what the open lesson [[2026-12-06-carbon-migration-before-deciding-to-build-a-feature-search]] forbids.

**What I did:** Corrected the claim to the operator: reverse lookup exists at depth 1 through `doc get`; a multi-level reverse walk and a path query do not exist in `doc graph`.

**Worth keeping:** The lesson already covers it; this is a second hit of [[2026-12-06-carbon-migration-before-deciding-to-build-a-feature-search]], in a conversation verdict, not only in a plan.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-before-you-write-that-codescout-lacks-something-search-for]]
