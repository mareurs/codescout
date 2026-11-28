---
kind: entry
status: settled
title: 'PV-63: The programme now yields ZERO buildable interventions'
closed: 2026-11-25
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-63
**Type:** decision
**Status:** settled
**Priority:** high
**Title:** The programme now yields ZERO buildable interventions
**Detail:** Standing state after round 14. Tier 4 killed (M2), Tier 1 closed as a class ([[2026-11-25-pv-26-closed-as-a-class-measured-on-the-corrected-target-and:PV-26]]), confabulation detection descoped ([[provenance-subsystem-recovered-entries:PV-12]]), stale-drift a weak repo-gated no ([[provenance-subsystem-recovered-entries:PV-24]]), retrieval granularity refuted (PV-7/PV-57), and now the sole surviving intervention killed ([[2026-11-25-pv-29-killed-the-buffering-hook-s-trigger-population-is:PV-29]]). Nothing in this programme is currently worth building. WHY THE RESIDUAL WASTE IS NOT ADDRESSABLE: after excluding browser data the source composition is file_read 27.9% (35.1% util), user_prompt 22.8% (9.6%), system_prompt 16.2% (3.4%), shell 11.1% (28.9%), symbol_lookup 6.6% (72.0%), search 6.0% (72.1%), tracker_memory 4.9% (60.3%). The two largest low-utilisation categories are user_prompt and system_prompt, which together are 39% of context at ~6% measured utilisation — and BOTH are cases where the metric is known-blind ([[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]]): instructions are used in ways reference-reuse cannot detect, and neither may be buffered or truncated on any account. The third is file_read, protected by [[provenance-subsystem-recovered-entries:PV-59]]. What is left is not waste we declined to chase; it is content this metric cannot price. DO NOT read this as 'measure more'. The correct reading is that the measurement programme did its job: it cost a few sessions and prevented four tiers plus a hook from being built.
**Evidence:** [[2026-11-25-pv-61-base64-image-data-was-counted-as-text-60-of-the-sample:PV-61]]; [[2026-11-25-pv-62-stratifying-by-size-selected-for-the-artifact-that:PV-62]]; [[2026-11-25-pv-29-killed-the-buffering-hook-s-trigger-population-is:PV-29]]; [[provenance-subsystem-recovered-entries:PV-59]]; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json
**Gated on:** -

#### PV-63 — The programme now yields ZERO buildable interventions
`decision` · **settled**
