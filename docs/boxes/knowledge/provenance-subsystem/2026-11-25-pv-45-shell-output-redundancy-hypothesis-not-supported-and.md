---
kind: entry
status: settled
title: 'PV-45: Shell-output redundancy hypothesis NOT supported — and moot once the bucket was split'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-45]]
**Type:** finding
**Status:** settled
**Priority:** low
**Title:** Shell-output redundancy hypothesis NOT supported — and moot once the bucket was split
**Detail:** Tested whether the (apparent) top-band shell collapse was repetition rather than volume: same command re-run, near-identical output each time, near-zero marginal utilisation. Measured per band within Langfuse. Repeated normalised lines are 0.0 / 1.5 / 0.7 / 1.0 / **2.2%** of shell bytes; bytes from an already-run command 3.1 / 8.4 / 4.3 / 7.2 / **9.6%**; whole outputs with >=90% line overlap 0.0 / 0.9 / 4.8 / 5.6 / 6.7%. The top/mid ratio is 2.1x but the ABSOLUTE level is ~2% — 97.8% of top-band shell bytes are novel lines, so redundancy explains nothing. NOTE ON THE FIRST READ: the script's verdict rule tested the RATIO and printed 'REDUNDANCY'; the absolute magnitude refutes it. A relative threshold on a tiny base is its own small instance of the [[2026-11-25-pv-44-a-classifier-s-default-return-value-masquerading-as-a:PV-44]] family. The question is moot anyway — shell was never the saturating term.
**Evidence:** round9.json; round10.json
**Gated on:** -
