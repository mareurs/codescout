---
kind: entry
status: settled
title: 'PV-8: large-context regime reconstructed from Langfuse'
closed: 2026-11-25
created: 2026-11-25
entry_kind: gap
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-8
**Type:** gap
**Status:** settled
**Priority:** -
**Title:** DONE — large-context regime reconstructed from Langfuse
**Detail:** 64 sessions reconstructed across 5 size bands (50KB..4.5MB), 11.4M injected tokens. observations.name is 'llm' ('claude-code' is the TRACE name) and each request carries the whole conversation, so the largest request per conversation IS a reconstructable session. Comparison deliberately run LARGE-vs-SMALL within Langfuse, not Langfuse-vs-transcript: the readers differ (no attachment records; system-reminders inline), so cross-instrument comparison would confound reader differences with regime differences. Resolves [[2026-11-25-pv-2-m1-s-verdict-rests-on-a-biased-sample:PV-2]].
**Evidence:** round2_langfuse.json
**Gated on:** -

#### PV-8 — large-context regime reconstructed from Langfuse
`gap` · **settled** (DONE) · resolves [[2026-11-25-pv-2-m1-s-verdict-rests-on-a-biased-sample:PV-2]] · evidence `round2_langfuse.json`
