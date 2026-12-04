---
kind: entry
status: live
title: Which tools do agents load with ToolSearch, as main agent or subagent, per day?
tags:
- probe
created: 2026-12-04
entry_kind: probe
log:
- '2026-12-04 live created codescout:d94ca7dd-dfa7-43cd-87ef-0255f5c08ea6'
source: session 2026-12-04, preload of references in codescout-companion 1.26.4
status_since: 2026-12-04
topics:
- tool-usage
- preload
---

**Measures:** **How often agents call ToolSearch select:<tool> themselves, per tool, as main agent or subagent, and per day.** A deferred tool costs one extra turn. A tool that agents load again and again is a candidate for the one preload line of hooks/session-start.mjs and hooks/subagent-guidance.mjs in codescout-companion. Reads the Claude Code session transcripts of five profiles, de-duplicates tool_use ids, and splits main from subagent by the /subagents/ path.

**Run:** `codescout py <attached script> [--since YYYY-MM-DD] [--profiles DIR ...] [--prefix mcp__codescout__] [--top N]`

**Why not usage.db:** usage.db records codescout calls only, and ToolSearch is not one.

**Know before you run it:** Count distinct tool_use ids, never records: a resumed session copies its history. A renamed tool counts like any other name: on 2026-11-27 and 2026-11-28 the installed SubagentStart hook still named semantic_search, so 1,083 injected copies sent agents to a dead name; 1.23.15 fixed it on 2026-11-29. Do not compare days across a plugin version change without reading the names. Whether the agent used the tool after loading it is not measured. Every count is a floor.

**Baseline, since 2026-11-29 (before references joined the preload, plugin 1.26.4 released 2026-12-04):** 241 ToolSearch calls; workspace 85 main and 60 sub; references 40 sub; symbols 37 main; run_command 25 sub. Re-run after a few days. Do not expect the count of `references` loads to fall: the preload line now names it, so every subagent that follows STEP 1 loads it in its first call, and the probe counts that call. The signal is the second metric, subagent transcripts with 2 or more ToolSearch calls (baseline 6 of 84 since 2026-11-29, 1.07 calls per transcript; main sessions 38 of 78, 1.94). The preload can save at most those extra round trips. About half of the subagents (40 loads in 84 transcripts) already added `references` to their one call, so the preload mostly moves a schema they would have loaded anyway; the others now pay about 240 tokens for a tool they may not use. If symbol_at or call_graph show many loads, consider them for the preload line.
