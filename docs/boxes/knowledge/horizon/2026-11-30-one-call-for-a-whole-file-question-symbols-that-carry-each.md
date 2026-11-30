---
kind: entry
status: open
title: 'One call for a whole-file question: symbols that carry each symbol''s reference count (or its callers), so a script stops fetching the second lookup symbol by symbol'
created: 2026-11-30
entry_kind: idea
log:
- '2026-11-30 open created codescout:4aeeff76-6307-4a32-9bea-c0cf4ee12151'
source: claude-plugins session claude-plugins-b9; measurements in claude-plugins docs/boxes/codemode/codemode (facts of 2026-11-30)
status_since: 2026-11-30
when: next
---

**What:** a way to ask codescout one question over a whole file or folder that today takes one lookup per symbol. First candidate: the `symbols` overview (path only) carries, for each symbol, the number of its references, for example a new argument `with_references: true` that adds a count, or a count of callers, to every row. The name is a placeholder; the shape is the point: one call returns "every symbol of register.ts with its span and its reference count".

**Why (measured in claude-plugins, 2026-11-30, Code Mode, Haiku and Sonnet, n=3 per cell):** the tasks that join a symbols result with a second lookup cost the most scripts: H (Function symbols longer than 20 lines, plus the lines that mention each) Haiku 11.0, Sonnet 14.0 scripts per run; K (the Function used the most, by name, span and count) Haiku 17.0, Sonnet 20.3; against 6.0 to 9.3 for symbols alone (C) and 5.3 to 6.7 for two greps (I). The scripts went to probing the shape of symbols, parsing its prose, and then asking the second question piece by piece: 13 to 16 read_file calls on a buffered handle in two Sonnet K runs, 22 references calls in one Haiku K run. Every answer was right; the cost is calls, not correctness. No agent could ask the whole-file question in one call.

**Parameters today (describeTool, 2026-11-30):** symbols takes name, exact, path, kind, include_body, depth, include_docs, force_mode, detail_level, offset, limit, time_budget_ms, scope, workspace; references takes symbol, path, offset, limit, scope, workspace. There is no reference count on a symbols row.

**To check before building:** (1) the cost of a reference count per symbol (one LSP references request per symbol: a file of 43 top-level symbols and 171 with children; limit it to top-level symbols or a given kind); (2) whether the same result is better as one tool (for example a "call_graph" overview) than an argument; call_graph exists (src/tools/symbol/call_graph/mod.rs) and may already hold the counts; (3) the output form: with the structuredContent experiment (this box) the row would be an object with a count field; in prose, a column.

**Test:** the baseline tasks H and K (and C, I) on two models, n=3, in claude-plugins docs/boxes/codemode/codemode; a build with the new argument is compared on the same tasks: scripts per run, shape probes, number of per-symbol calls.
