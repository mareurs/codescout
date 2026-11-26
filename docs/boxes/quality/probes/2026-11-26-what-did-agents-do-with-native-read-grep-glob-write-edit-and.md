---
kind: entry
status: live
title: What did agents do with native Read, Grep, Glob, Write, Edit and Bash, and did the companion guard block it?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- tool-usage
---

**Measures:** **What agents did with native Read, Grep, Glob, Write, Edit and Bash, in which directories, as main agent or subagent, and whether the companion guard blocked it.** Reads the session transcripts of the Claude Code profiles in one pass (6,038 files in about a minute), pairs each native `tool_use` with its result, merges the copies a resumed session makes, and prints outcome classes, the cwd class, subagent type and description, native-against-codescout counts per week, and what followed a block

**Run:** `codescout py <attached script> [--since YYYY-MM-DD] [--profiles DIR ...] [--main-checkout PATH] [--jobs N] [--json]`; its own suite: `python3 -m pytest tests/test_probe_native_tool_usage.py`

**Why not usage.db:** `usage.db` cannot answer this question. It records codescout's own calls only, MCP calls plus the `call:doc` rows that `codescout call` writes, and no native tool.

**Know before you run it:** **Count distinct tool_use ids, never records:** a resumed session copies its history (44,430 records were 34,660 calls, 2026-11-02), and some copies have no timestamp or cwd; the probe takes the earliest ts and the first cwd across the copies. **The cwd class is the EXACT cwd**, because the guard reads its config at `<cwd>/.claude/codescout-companion.json`: a subdirectory of the checkout is a different class. **"Instead of" is not shown:** the probe knows codescout was used somewhere in the transcript, not that an alternative existed for this call, and it does not measure what followed a refusal. Outcome classes come from strings seen on 2026-11-02; a new refusal wording lands in `other_error`, so read that count before concluding a guard went quiet. Only transcripts still on this machine, in the profiles given, count: every figure is a floor. **A first ad-hoc version of the concentration figure keyed its lookup with three fields against a four-field dictionary, matched nothing, and printed "all in transcripts with more codescout calls"; the true figure was 68% (1,458 of 2,159). The suite now pins it.** Measured 2026-11-02 since 2026-09-23: 4,180 of 4,263 native Read/Grep/Glob calls succeeded in the main checkout, where the guard is off, and 73% were blocked elsewhere; 2,098 of the 2,159 native source reads that succeeded there were a subagent's
