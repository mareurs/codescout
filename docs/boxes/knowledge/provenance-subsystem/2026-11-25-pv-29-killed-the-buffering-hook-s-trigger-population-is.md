---
kind: entry
status: killed
title: 'PV-29: Killed: the buffering hook''s trigger population is empty once browser data is excluded'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 killed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-29
**Type:** task
**Status:** killed
**Priority:** -
**Title:** KILLED — the buffering hook's trigger population is empty once browser data is excluded
**Detail:** REVERSED 2026-08-04 (round 14). This entry previously read SHIP THIS. It no longer does. The trigger was per-call payload size >=32KB = 137 calls carrying 61.1% of information-bearing tokens ([[provenance-subsystem-recovered-entries:PV-48]]). Those figures were computed over a corpus in which ONE tool, chrome-devtools `take_screenshot`, contributed 59.8% of all tool-result bytes (71 calls, 22.04MB) as base64 image data ([[2026-11-25-pv-61-base64-image-data-was-counted-as-text-60-of-the-sample:PV-61]]). Excluding the chrome-devtools server: >=32KB falls to 63 calls / 24.9% of tokens, >=128KB to 14 calls / 11.4%. Composition above 32KB becomes file_read 44.4%, system_prompt 39.5%, user_prompt 16.0% — and mcp_other 0.0%. THE HOOK MATCHES `mcp__.*`. After exclusion there are ZERO non-browser MCP calls at or above 32KB anywhere in the corpus. No codescout tool ever produced one, because codescout already buffers at TOOL_OUTPUT_BUFFER_THRESHOLD = 10,000 bytes. The only tool results left above 32KB are 16 native `Read` calls — precisely the repo-source reads [[provenance-subsystem-recovered-entries:PV-59]] forbids capping. The intervention would fire on nothing it is allowed to act on. Not weakened: empty. SCOPE LIMIT, stated honestly: the corpus contains few third-party MCP servers other than chrome-devtools (researcher: 16 calls/0.15MB; edu-planner-db: 73 calls/0.07MB), so 'no MCP server needs buffering' generalises weakly. A future corpus with heavy non-browser MCP use could revive this. What CANNOT revive it is the present evidence base. || CORRECTED 2026-08-05 (round 15, full population). The round 14 claim 'ZERO non-browser MCP calls at or above 32KB anywhere in the corpus' was measured on 34 distinct sessions and was an overreach. Over all 444 sessions the true figure is TWO calls: `mcp__edu-planner-db__execute_sql` (1 call, 36KB, of 263 calls / 0.42MB total) and `mcp__researcher__research` (1 call, 34KB, of 23 calls / 0.17MB total). A PostToolUse hook matching `mcp__.*` at a 32KB threshold, with chrome-devtools excluded, would intercept **0.07 MB of 62.5 MB of tool-result bytes = 0.11%**. THE VERDICT IS UNCHANGED AND NOW BETTER SUPPORTED — 2 calls in 444 sessions is not a population worth a hook — but the entry previously said 'empty', and empty was false. Complete >=32KB inventory for the corpus: take_screenshot 57 calls/17.00MB, native `Read` 53/6.90MB, WebFetch 3/0.12MB, Skill 1/0.11MB, TaskOutput 3/0.10MB, take_snapshot 2/0.08MB, evaluate_script 1/0.05MB, execute_sql 1/0.04MB, research 1/0.03MB. The largest non-browser producer is native `Read` at median 151KB — protected by [[provenance-subsystem-recovered-entries:PV-59]].
**Evidence:** [[2026-11-25-pv-61-base64-image-data-was-counted-as-text-60-of-the-sample:PV-61]]; [[2026-11-25-pv-62-stratifying-by-size-selected-for-the-artifact-that:PV-62]]; [[2026-11-25-pv-63-the-programme-now-yields-zero-buildable-interventions:PV-63]]; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json; [[2026-11-25-pv-65-the-langfuse-arm-sampled-64-requests-from-63-574-and:PV-65]]; [[2026-11-25-pv-66-full-population-re-run-what-actually-changed-and-what:PV-66]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-29 — Killed: the buffering hook's trigger population is empty once browser data is excluded
`task` · **killed**
