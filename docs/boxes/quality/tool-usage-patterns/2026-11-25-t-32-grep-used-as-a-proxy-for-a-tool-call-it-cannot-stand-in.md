---
kind: entry
status: recorded
title: 'T-32: grep used as a proxy for a tool call it cannot stand in for'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-32
**Tool:** grep
**Verdict:** wrong-tool
**Session:** cross-machine catalog restore, 2026-08-28
**Summary:** Used grep three times to answer questions only the real call could answer, and each returned a plausible NUMBER rather than an error. (1) Counting bare `---` to find duplicate frontmatter: 22 hits, all false, because session logs use `---` as an entry separator; counting `kind:` gives 1. (2) Filtering doctor output by an absolute project path: matched nothing, reading exactly like 'this project is clean', because response paths are relativized. (3) Ranking trackers by documented-query count: line-scoped grep said 0 and file-scoped said 5 for the SAME tracker; executing the entry_filter query was the only method that separated 'queries this' from 'mentions both'.
**Prompt gap:** Iron Law 3 and the decision quickref route grep vs semantic_search vs references, but nothing warns that grep answers a DIFFERENT question than the tool call it is standing in for — co-occurrence, not usage. Candidate line: 'when a proxy and the real call disagree, the proxy is measuring co-occurrence; run the thing.' Also: anchor detection on structure (line-start, key prefix), never on a keyword, since prose and field share a vocabulary by construction. Recorded in memory `gotchas` § Co-Occurrence Is Not Usage.

### T-32 — grep used as a proxy for a tool call it cannot stand in for

**Session:** cross-machine catalog restore, 2026-08-28  
**Tool:** `grep`  
**Verdict:** wrong-tool

Three times in one session, grep answered a *different question* than the one asked,
and each time returned a plausible **number** rather than an error — which is what
makes the class dangerous.

1. **Counting bare `---` to find duplicate frontmatter** → 22 affected trackers, **all
   false**. Session logs use `---` as an entry separator: same string, different
   position. Counting a frontmatter-only key (`kind:`) gives the true answer, **1**.
2. **Filtering `doctor` output by an absolute project path** → matched **nothing**,
   reading exactly like "this project is clean". Response paths are relativized, so
   project-internal ones are relative and only foreign repos stay absolute. The filter
   tested a string form the data never uses.
3. **Ranking trackers by documented-query count** → line-scoped grep said **0** and
   file-scoped said **5** for the *same* tracker. Neither is closer to the truth; both
   measure co-occurrence. Executing the `entry_filter` query was the only method that
   separated "queries this" from "mentions both", and it changed the worklist from 18
   trackers to 4.

**Prompt gap.** Iron Law 3 and the Search/Edit quickref route *between* grep,
`semantic_search` and `references`, but nothing warns that grep standing in for a tool
call measures **co-occurrence, not usage**. Candidate line: *"when a proxy and the real
call disagree, the proxy is measuring co-occurrence — run the thing."* Paired rule,
already in `get_guide("tracker-conventions")` for field detection and generalisable:
anchor detection on **structure** (line-start, a key prefix), never on a keyword, since
prose and field share a vocabulary by construction.

Recorded in memory `gotchas` § *Co-Occurrence Is Not Usage — Run The Query*.
