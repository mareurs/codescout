---
kind: entry
status: settled
title: 'PV-32: Source type x context size: the granularity reading is CONFIRMED — decay is differential, not uniform'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-32]]
**Type:** finding
**Status:** settled
**Priority:** med
**Title:** Source type x context size: the granularity reading is CONFIRMED — decay is differential, not uniform
**Detail:** Crossed round 1's source taxonomy with round 2's size bands, run INSIDE the Langfuse instrument per W-4. Line utilisation M->XXL: file_read 66.5%->20.9% (0.31x), tool_output 19.6%->2.1% (0.11x), symbol_lookup 81.8%->70.5% (0.86x), search 50.4%->68.4% (1.36x), tracker_memory 40.9%->78.4% (1.92x). Coarse-grained sources decay hard; fine-grained sources hold or improve. This is NOT uniform dilution, so 'inject at finer granularity' is the right frame and 'inject less' is not. UNPREDICTED SECOND RESULT: share of context inverts with size — tool_output goes 5.8% -> 77.6% of all context while symbol_lookup goes 8.8% -> 1.1% and search 1.9% -> 1.4%. In the largest sessions three quarters of context is shell output at ~2% utilisation, and the efficient sources have nearly vanished. The dominant waste in the large regime is tool output, not file reads. AMENDED BY [[provenance-subsystem-recovered-entries:PV-57]]: the file_read decay (66.5% -> 20.9%) is COMPOSITION, not decay. Split by path class, source-file utilisation RISES with context size (58.9 / 63.1 / 81.9 / 81.2 / 84.4%) while external-file utilisation collapses (51.4 / 70.7 / 34.3 / 23.8 / 7.7%) and external reads are 52-92% of file_read tokens in every band. The 'coarse sources decay, fine sources hold' framing therefore does NOT hold for file_read, which was its main evidence. What survives is narrower: sources whose payloads are large and non-repo are poorly utilised, which is [[provenance-subsystem-recovered-entries:PV-48]]'s size rule again rather than a granularity finding.
**Evidence:** round2_langfuse.json cross-tab; round13.json
**Gated on:** -
