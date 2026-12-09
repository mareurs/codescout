---
kind: entry
status: live
title: 'HarnessTax: Claude Code''s extra cost comes from tool definitions, subagents and context'
benchmark: SWE-bench Lite, Terminal-Bench 2.0, Terminal-Bench 4.0
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- Codex CLI
- Pi
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2612.05657
status_since: 2026-12-05
---

**Valid:** dated 2026-12-03

**Claim:** The cost gap of Claude Code over Pi has three measured sources: the tool definitions in every call, subagents, and accumulated context on long tasks.

**Numbers:**
- First call with Fable 5 is about 32K tokens on TB4 (33.5K on SWE-bench Lite), mostly tool definitions; about 6K are instructions.
- Claude Code never calls 18 of its 23 tools on SWE-bench Lite with Fable 5; their definitions are 31 % of its cost.
- On short tasks (Fable 5, SWE-bench Lite), tool definitions and instructions explain 94 % of the extra cost over Pi.
- On long tasks (TB4), accumulated context is 51 % of the extra cost and new output 25 %.
- Subagents explain 72 % of Claude Code's extra cost over Pi with GPT-5.6 Luna on SWE-bench Lite (cost ratio 5.1x, success +2.2).
- Codex subagent ablation (GPT-5.6 Sol): TB2 cost 3.0x for 60.0 % versus 63.3 % success; TB-Science cost 14.2x. Pooled success -7.3 % (p=0.055), not significant after Holm.
- Tool-output cap of 2,000 tokens cuts cost 26 % with Luna (CI -36 % to -12 %) and 14 % with Sol (CI -21 % to -6 %).
- Concise tool descriptions (-492 tokens per first call) gave no detectable cost change.
- Claude Code compaction (Opus 5.5, TB4): a lower threshold (167K to 100.8K or 64.8K) gives 1.47-1.70x cost and 13-24 % lower success. A 1M window with no compaction has no detectable effect.

**Caveats:** Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us. Only the first 100,000 of 239,756 characters were read.

**For codescout:** codescout is an MCP server, so its tool schemas sit in that same per-call prefix. Unused advertised tools cost tokens on every call, and a cap on tool output cut cost with a CI that excludes zero. Both support a small advertised surface and bounded outputs.
