---
kind: entry
status: partial
title: Claude Code receives the semantic search rule before loading its schema
closed: 2026-11-28
created: 2026-11-28
entry_kind: audit
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> partial codescout:anonymous'
status_since: 2026-11-28
---

**Symptom** — Claude Code recorded one semantic search in 5,156 MCP calls in the fixed window from 2026-11-27 12:48:15 UTC to 2026-11-28 00:48:15 UTC.

**Prompt under audit** — The semantic search routing rule in [server instructions](../../../../src/prompts/source.md), the description and input schema in [SemanticSearch](../../../../src/tools/semantic/semantic_search.rs), and Claude Code's delivery of those surfaces.

**Read-as-stranger gap** — The agent sees the rule and tool name before it can invoke the search. The default first request asks it to load a separate tool schema through ToolSearch. The description is available after that step and describes the operation. The startup rule supplies the choice between semantic and lexical search.

**Decoration to cut** — The measurement identifies no redundant text whose removal could account for the low use.

**Contract and placement** — A loopback fixture captured requests from Claude Code 2.1.332 with a disposable profile, the live CodeScout MCP server and a synthetic credential. Only the fixture generated replies. With default tool search, the first request contained the routing rule under MCP Server Instructions, the tool name in the message context, and 12 callable tool definitions including ToolSearch. The semantic search schema and description appeared in the next request after a fixture-issued ToolSearch selection in a separate run with deferred search enabled. With ENABLE_TOOL_SEARCH=false, the first request carried the rule and the schema among 44 tool definitions. The control without CodeScout omitted both the rule and the schema. The fixture's independent system-prompt marker arrived in all three first-request controls.

**Eval status** — Request delivery was observed in the fixture. A read-only join of the project usage database to transcript files across local Claude profiles covered 12 of 13 session keys and 5,119 of 5,156 MCP rows in the window. One key with 37 rows had no matching local transcript. Tool use IDs deduplicated repeated records. The observable discovery event is a tool result containing a CodeScout tool_reference. The 13 root discovery results contained zero references to semantic_search. The 39 child discovery results contained six, alongside 29 grep and 28 symbols references across those results. One of the six was followed by a semantic search in the same child transcript within the window. This is also the sole semantic search in the database cohort.

**Recommended next move** — Grade discovery opportunities in the original tasks, then compare the first source-search choice in matched Claude runs that vary the initial availability of the semantic search schema. Hold the initial routing text, tasks and competing tools fixed. Record target-in-results as well as tool choice.

**Prediction** — If deferred schema exposure contributes to the low rate, early availability should increase first use on tasks that describe a behavior and supply no exact code name. The observed MCP-call share does not estimate the number of those opportunities.

**Confidence** — High for the captured request shapes, bounded to this CLI version and fixture. Medium for recorded discovery in the covered traces. Causal effect on tool choice is unmeasured.

**Outcome** — Partial. The first-request omission seen in [[2026-11-26-task-local-semantic-search-guidance-changes-codex-routing-in]] did not reproduce in the Claude fixture. The low observed discovery rate and the outcome after discovery leave distinct hypotheses to test.

## Closed

The rule reached the first Claude Code request under default tool search. ToolSearch added the schema in the forced-discovery fixture. Six recorded child discoveries and one subsequent use in the covered cohort establish exposure and follow-through counts. The causal effect of preloading the schema remains unmeasured.
