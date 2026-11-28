---
kind: entry
status: settled
title: 'PV-66: Full-population re-run: what actually changed, and what held'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-66
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Full-population re-run — what actually changed, and what held
**Detail:** 444 sessions, one observation each. CHANGED (all were sample artifacts): screenshot share of bytes 59.8% -> ~10%; sessions taking screenshots 18.8% -> 2.9%; pooled M1 with browser 15.2% -> 27.1% and excluded 29.1% -> 32.3%; >=32KB after exclusion 63 calls/24.9% -> 141 calls/21.2%; >=128KB 14 calls/11.4% -> 28 calls/11.9%; and [[2026-11-25-pv-29-killed-the-buffering-hook-s-trigger-population-is:PV-29]]'s trigger population 'empty' -> 2 calls. HELD, at 4x the measurable n: M1's >60% kill condition does not fire (32.3%). The >=32KB residual is protected or unbufferable content — file_read 40.2%, user_prompt 34.3%, system_prompt 25.0%, mcp_other 0.6% (99.5% in the first three). No codescout tool reaches 32KB ([[2026-11-25-pv-64-codescout-s-own-output-discipline-is-confirmed-healthy:PV-64]]). STRENGTHENED: utilisation RISES with session size rather than decaying — S 4.9% (n=8), M 21.5% (n=13), L 34.4% (n=32), XL 35.2% (n=75), XXL 13.8% (n=6). The 'context decays with size' premise that motivated the whole context-economy strand is not merely unsupported, it is backwards over the range where n is real. SOURCE COMPOSITION (browser excluded, share / line-utilisation): file_read 24.1% / 38.8%, user_prompt 23.3% / 8.9%, shell 13.9% / 32.3%, system_prompt 13.0% / 4.4%, symbol_lookup 6.5% / 81.7%, tracker_memory 6.1% / 64.9%, search 6.0% / 75.4%, subagent_return 2.5% / 46.0%, mcp_other 2.4% / 30.7%. symbol_lookup is the best-utilised source in the corpus by a wide margin. NOTE ON [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]]: the raw file_read/symbol_lookup gap is now larger (38.8% vs 81.7%), but [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]] was refuted on DOMAIN grounds (PV-57/PV-58) and that argument is independent of sample size. Do not read this row as a resurrection; a population-scale like-for-like has NOT been run.
**Evidence:** [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]; [[2026-11-25-pv-67-m1-is-undefined-for-70-of-the-corpus-and:PV-67]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-66 — Full-population re-run: what actually changed, and what held
`finding` · **settled**
