---
kind: entry
status: settled
title: 'PV-61: Base64 image data was counted as text — 60% of the sample, ~10% of the population'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-61
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Base64 image data was counted as text — 60% of the SAMPLE, ~10% of the population
**Detail:** `mcp__plugin_chrome-devtools-mcp_chrome-devtools__take_screenshot` contributed 22.04MB across 71 calls = 59.8% of ALL tool-result bytes in the Langfuse corpus; the whole chrome-devtools family is 63.2%. Character-class census of all 71 payloads: 71/71 are >90% base64, median fraction of the payload inside a contiguous >=200-char base64 run is 100.0%, median whitespace 0.00%. 37 of 71 hit `flatten()`'s 400,000-byte truncation cap, so 22.04MB is a FLOOR. MECHANISM: measure.py and round10.py both call `flatten(tool_result['content'])`, which is `json.dumps(x)[:400_000]`. A tool_result carrying an image content block gets its base64 payload stringified and counted as text. THIS IS NOT AN OUTLIER, IT IS A DEFECT: base64 contains zero codebase-specific tokens by construction, so it simultaneously inflated the denominator of every share figure and depressed measured utilisation. Nine rounds of analysis ran on top of it. The transcript corpus is far less affected — 7.73% of tool bytes, 12 of 2,557 sessions — so transcript-derived results (M2, M3, M5, rounds 1-7) stand; the Langfuse band work (rounds 8-13) does not. FIX for any re-run: drop image content blocks before flattening, and census the corpus by producing tool before measuring anything. || MAGNITUDE CORRECTED 2026-08-05 (round 15, [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]). The DEFECT is confirmed and unchanged: `flatten()` is `json.dumps`, image blocks were stringified, base64 entered the text accounting. The SHARE was a sampling artifact. At session level over the full population: 13 of 444 sessions (2.9%) ever take a screenshot, there are 73 distinct images corpus-wide, and they are ~22MB of a 210MB corpus = ~10% of bytes (sessions containing them hold 18.7% of corpus bytes). The round 14 sample reported 59.8% because it had drawn 71 of the 73 screenshots that exist in the entire corpus while sampling a thin slice of everything else — the top band it over-weighted is exactly where screenshots live. Both numbers are arithmetically correct about their own denominators; only the population one describes reality. Quote ~10%, not 60%.
**Evidence:** round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json; [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-61 — Base64 image data was counted as text — 60% of the sample, ~10% of the population
`finding` · **settled**
