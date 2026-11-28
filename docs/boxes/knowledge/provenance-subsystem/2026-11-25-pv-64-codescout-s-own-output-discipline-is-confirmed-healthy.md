---
kind: entry
status: settled
title: 'PV-64: codescout''s own output discipline is confirmed healthy — by absence'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-64
**Type:** finding
**Status:** settled
**Priority:** med
**Title:** codescout's own output discipline is confirmed healthy — by absence
**Detail:** Incidental but load-bearing for [[provenance-subsystem-recovered-entries:PV-43]]. Across the Langfuse corpus, NO `mcp__codescout__*` tool produced a single tool_result at or above 32KB. Per-tool totals: run_command 2,270 calls / 2.41MB, read_file 810 / 2.10MB, symbols 604 / 1.40MB, grep 696 / 1.33MB, read_markdown 334 / 1.14MB, artifact 223 / 0.79MB — all with 0 calls >=32KB. That is exactly the signature of a working TOOL_OUTPUT_BUFFER_THRESHOLD at 10,000 bytes. By contrast the tools that DID exceed 32KB were chrome-devtools (74 calls) and native `Read` (16 calls) — neither of which passes through codescout's buffer. The progressive-disclosure mechanism is doing its job on the surface it governs; the gap [[provenance-subsystem-recovered-entries:PV-43]] describes is real but is a robustness gap, not an observed failure. || CONFIRMED AT FULL POPULATION 2026-08-05 (round 15). Across all 444 sessions and 62.5MB of tool-result bytes, ZERO `mcp__codescout__*` calls reach 32KB. This one survived the sample-to-population transition unchanged, because it is an absence claim over a large call count (thousands of codescout calls), not a share of a contaminated denominator.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-43]]; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-64 — codescout's own output discipline is confirmed healthy — by absence
`finding` · **settled**
