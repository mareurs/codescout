---
kind: entry
status: settled
title: 'PV-42: REVERSED — shell share is NOT monotonic; the climber is THIRD-PARTY MCP output'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-42]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** REVERSED — shell share is NOT monotonic; the climber is THIRD-PARTY MCP output
**Detail:** Round 8 reported shell share climbing monotonically 5.8% -> 77.6% and called shell output the mechanism driving saturation. WRONG, and the error was mine: `tool_source_type()` returns "tool_output" as its DEFAULT for any unrecognised tool, so that bucket was a catch-all conflating shell with every third-party MCP server ([[2026-11-25-pv-44-a-classifier-s-default-return-value-masquerading-as-a:PV-44]]). Split properly, SHELL share is 5.5 / 7.1 / 13.3 / 11.1 / 2.5% across the five bands — it peaks in the middle and FALLS in the top band — and shell line-utilisation stays healthy at 40.8 / 22.0 / 28.5 / 37.2 / 19.3% with no cliff. The monotonic climber is `mcp_other` (third-party MCP servers): 0.3 / 1.7 / 1.3 / 15.5 / **75.1%**, at utilisation 0.0 / 10.2 / 24.4 / 8.2 / **1.9%**. In the top band 95.6% of that bucket is one browser-automation MCP server; shell is 3.2%. SCOPE CAVEAT: 11 of 13 top-band sessions carry >1MB of it, across 2 repos, with 57.8% concentrated in one — distributed enough not to be a single project's anomaly, narrow enough that it is one tool CLASS, not a general law. || REVERSED A SECOND TIME 2026-08-04, on sampling grounds rather than labelling grounds ([[2026-11-25-pv-62-stratifying-by-size-selected-for-the-artifact-that:PV-62]]). The first reversal (PV-44/F-10) found the climbing bucket was a catch-all, not shell. Round 14 finds the BAND AXIS itself was confounded: stratifying by context size selected for the artifact that creates context size. Any claim of the form 'as context grows, X' drawn from rounds 8-13 needs re-derivation on the clean subset, where the top band has n=2.
**Evidence:** round10.json; round8.json; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json
**Gated on:** -
