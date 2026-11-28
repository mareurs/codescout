---
kind: entry
status: open
title: 'PV-46: A per-event budget in a system with an unbounded event count is statically detectable — ask what bounds the'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-46
**Type:** hazard
**Status:** open
**Priority:** high
**Title:** Per-event budgets with no stated aggregate bound are STATICALLY detectable — make it a review rule
**Detail:** All three flat-constant failures ([[provenance-subsystem-recovered-entries:PV-37]] cost per firing, [[provenance-subsystem-recovered-entries:PV-41]] Tier-2 narrowing, [[provenance-subsystem-recovered-entries:PV-43]] output-buffer threshold) share one shape: a per-EVENT budget in a system with an unbounded event COUNT. Each constant is correct locally and wrong cumulatively — 10 KB per call is a sensible per-call budget and is only wrong because nothing sums it. That makes the class statically detectable, just not at the call site: read the constant surface and ask of every per-event limit, 'what bounds the number of events?' If nothing does, the constant is load-bearing at a scope it was never specified for. Promotes this from a measurement-only discovery to a reviewable rule, which matters because it has now recurred three times in unrelated subsystems. FOURTH INSTANCE, and the first located OUTSIDE codescout: Claude Code's own MAX_MCP_OUTPUT_TOKENS defaults to 25,000 tokens per call with a warning at 10,000. That guard works exactly as specified and is irrelevant at session scale — a top-band session carries ~2.7MB of MCP output, on the order of 670,000 tokens, i.e. roughly 27+ fully compliant calls. Per-event budget, unbounded event count, correct locally and wrong cumulatively. Because it sits upstream of this codebase entirely, PV-46 is not a codescout code-quality observation — it is a pattern in how agent tooling is specified generally.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-37]]; [[provenance-subsystem-recovered-entries:PV-41]]; [[provenance-subsystem-recovered-entries:PV-43]]; Claude Code MAX_MCP_OUTPUT_TOKENS
**Gated on:** -

#### PV-46 — A per-event budget in a system with an unbounded event count is statically detectable — ask what bounds the events
`hazard` · **settled** · the fourth instance, and the first outside codescout · heading added 2026-08-28; title VERBATIM from § The four transferable rules
