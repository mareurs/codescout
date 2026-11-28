---
kind: entry
status: settled
title: 'PV-47: REFUTED — utilisation is NOT one decay law; source predicts in the normal range, size only in the tail'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-47]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** REFUTED — utilisation is NOT one decay law; source predicts in the normal range, size only in the tail
**Detail:** Hypothesis: mcp_other (whole pages), file_read (whole files) and symbol_lookup / search (small targeted results) are one relationship — utilisation decays with per-call payload size regardless of source. Tested on 12,335 per-call records within Langfuse. REFUTED on two counts. (1) The pooled curve is an INVERTED U, not a decay: 6.9% / 28.1% / **51.7%** / 32.9% / 4.7% / 0.0% across <500B / 500B-2K / 2-8K / 8-32K / 32-128K / >128K. Small payloads are poorly utilised too, so 'smaller is better' is false at the low end. (2) Controlling for size, SOURCE still separates strongly — within-bin spread median 45.9% against an across-bin range of 51.7%. In the <500B bin alone: symbol_lookup 47.2%, search 51.4%, file_read 16.5%, mcp_other 8.5%, shell 4.4% — a 10x spread at identical payload size. What IS true is a ceiling effect in the tail: >=32KB payloads run at 0.8% utilisation regardless of source. Two effects, not one law — and the tail effect is the actionable one ([[provenance-subsystem-recovered-entries:PV-48]]). AMENDED (round 12): the left arm of the inverted U is COMPOSITION, not size. In the <500B bin, low-utilisation sources supply 82.5% of tokens (shell 29.2%, user_prompt 27.8%, system_prompt 19.1%, mcp_other 6.4%) while symbol_lookup and search sit at 47.2% and 51.4% utilisation in that same bin. So small payloads are not intrinsically badly used; the bin average is dragged by its mix. The pooled curve therefore confounds a size effect with a changing source mix across bins, and the per-source-per-bin table is the one that separates them. This does not weaken the threshold but it changes its justification: size is preferable as the SAFE variable, not the causal one.
**Evidence:** round11.json; round12.json
**Gated on:** -
