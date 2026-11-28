---
kind: entry
status: open
title: 'PV-43: The output-buffer threshold is a PER-CALL flat constant with no cumulative accounting — third instance'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-43]]
**Type:** hazard
**Status:** open
**Priority:** med
**Title:** The output-buffer threshold is a PER-CALL flat constant with no cumulative accounting — third instance
**Detail:** Answers the pointer question: `shell_output_limit_bytes` was never retired functionality — it was a config key that was accepted, documented, and a SILENT NO-OP, removed as vestigial (archived bug 2026-06-28). Nothing was lost. The mechanism that DOES exist is the progressive-disclosure buffer: TOOL_OUTPUT_BUFFER_THRESHOLD = 10,000 bytes with INLINE_BYTE_BUDGET = 9,000 (src/tools/core/types.rs:22-27), applied PER CALL with no accounting of accumulated session context. 500 calls each just under the threshold reach ~4.5MB inline — precisely the 2.5MB+ band. That is the flat-constant mistake for the THIRD time ([[provenance-subsystem-recovered-entries:PV-37]] cost-per-firing, [[provenance-subsystem-recovered-entries:PV-41]] Tier-2 narrowing, now this). What [[provenance-subsystem-recovered-entries:PV-42]] supports is a threshold CONDITIONAL on accumulated context size, not a fixed byte cap — and it is a policy change on when output goes to a @tool_* buffer rather than inline, not new machinery. SCOPE CORRECTION ([[provenance-subsystem-recovered-entries:PV-42]] reversal): the per-call flat-constant critique is still sound, but codescout's buffer governs only codescout's own tool results. The bucket that actually saturates large contexts is a third-party MCP server's output, which never passes through TOOL_OUTPUT_BUFFER_THRESHOLD at all. A cumulative-context-conditional threshold in codescout would improve codescout's own footprint — which the data says is already healthy — and would not touch the dominant term. || ROUND 14 NOTE. The critique stands as a design observation and is now the ONLY part of the context-economy strand still standing, but it has no measured benefit behind it: codescout's own tool results never exceeded 32KB anywhere in the corpus (0 calls across every mcp__codescout__* tool), which is what a working 10,000-byte buffer looks like. A cumulative-context-conditional threshold would be a correctness improvement to a mechanism that is not currently failing. Do not cite [[provenance-subsystem-recovered-entries:PV-48]]'s numbers in support of it.
**Evidence:** round8.json; docs/issues/archive/2026-06-28-vestigial-shell-output-limit-bytes.md; src/tools/core/types.rs:22; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json
**Gated on:** -
