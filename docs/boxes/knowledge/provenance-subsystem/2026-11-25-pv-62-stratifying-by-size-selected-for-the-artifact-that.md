---
kind: entry
status: settled
title: 'PV-62: Stratifying by size selected for the artifact that creates size'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-62
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** Stratifying by size selected for the artifact that creates size — and the axis was conversation depth, not session size
**Detail:** The Langfuse sample was stratified into five bands by total context size, and every 'does X change with context size' conclusion in rounds 8-13 rides that axis. Browser-bearing sessions by band: S 0/10, M 0/13, L 0/14, XL 1/14, XXL 11/13. Browser share of tool bytes: 0%, 0%, 0%, 19.9%, 81.2%. Base64 screenshots make a session enormous, so 'the largest-context band' was operationally 'the browser band'. The confound is not noise added to a real trend; it IS the trend. On clean sessions utilisation reads S 19.0%, M 35.7%, L 32.8%, XL 31.5%, XXL 6.2% (n=2) — rising then flat, not decaying. TRANSFERABLE RULE: when you stratify by a magnitude, ask what MAKES things big in that corpus before reading anything off the axis. A stratification variable that is caused by one producer is a producer axis wearing a magnitude label. Sibling of [[2026-11-25-pv-25-metric-granularity-is-a-free-parameter-so-pre-register:PV-25]] (pin the unit) and [[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]] (what can this metric not see) — this one is 'what does this sampling frame actually select for'. || DEEPENED 2026-08-05 (round 15, [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]). The confound is worse than 'browser sessions cluster in the top band'. A Langfuse observation is ONE REQUEST, and each request re-sends the whole conversation so far — 143 requests per session on average, so summing observation lengths double-counts by 165x. A session therefore does not SIT in a size band, it TRAVERSES every band as it grows. The five bands were strata of CONVERSATION DEPTH wearing size labels: sampling the top band meant sampling late turns of long conversations, and screenshots (~347KB median) are what push a conversation there. Re-banded at session level (one observation per session, the longest = full final context) the population is S 304, M 15, L 36, XL 79, XXL 10 — nothing like the request-level shape (S 17,003, M 16,636, L 15,160, XL 12,075, XXL 567), and 111 sessions sit below the old 50KB floor that the original design excluded outright.
**Evidence:** [[2026-11-25-pv-61-base64-image-data-was-counted-as-text-60-of-the-sample:PV-61]]; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json; [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-62 — Stratifying by size selected for the artifact that creates size
`hazard` · **settled** · the axis was conversation depth, not session size
