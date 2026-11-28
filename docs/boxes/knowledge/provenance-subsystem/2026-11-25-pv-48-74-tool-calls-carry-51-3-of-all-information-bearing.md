---
kind: entry
status: superseded
title: 'PV-48: 74 tool calls carry 51.3% of all information-bearing context and are referenced 0.0%'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 superseded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-48]]
**Type:** finding
**Status:** superseded
**Priority:** high
**Title:** 74 tool calls carry 51.3% of all information-bearing context and are referenced 0.0%
**Detail:** The sharpest actionable number produced in eleven rounds, and it is a SIZE rule, not a source rule. Per-call payload thresholds over 12,335 information-bearing calls: >=8KB = 633 calls, 76.3% of tokens, 7.2% utilisation; >=32KB = 137 calls, 61.1% of tokens, 0.8%; >=128KB = **74 calls, 51.3% of tokens, 0.0%**. Half of all information-bearing context arrives in 74 payloads and none of it is ever referenced. Composition above 32KB: mcp_other 80.3% (74 calls), file_read 8.8% (16 calls), system_prompt 7.7%, user_prompt 3.1%. Because it is expressible as a size threshold it is general — it predicts unmeasured tools, and it puts codescout's own file_read back in scope, which a source rule scoped to a third-party MCP server would not. || SUPERSEDED 2026-08-04 (round 14, [[2026-11-25-pv-61-base64-image-data-was-counted-as-text-60-of-the-sample:PV-61]]). Every figure in this entry has a denominator that is 59.8% base64 screenshot data. Corrected: >=8KB 633->519 calls, 76.3%->53.2% of tokens; >=32KB 137->63 calls, 61.1%->24.9%; >=128KB 74->14 calls, 51.3%->11.4%. The cliff at 32KB does not survive: what remains above it is file_read (44.4%), system_prompt (39.5%) and user_prompt (16.0%), i.e. protected or unbufferable categories.
**Evidence:** round11.json; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json
**Gated on:** -
