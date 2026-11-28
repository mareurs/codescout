---
kind: entry
status: settled
title: 'PV-57: file_read''s decay is COMPOSITION — source-file utilisation RISES with context size'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-57]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** file_read's decay is COMPOSITION — source-file utilisation RISES with context size
**Detail:** [[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]]'s check applied to the surviving finding, and it eliminated it. A 128KB source file is rare; files that size are lockfiles, generated code, minified bundles, fixtures, logs — which is why file_read was 100% zero-spec above 128KB ([[provenance-subsystem-recovered-entries:PV-52]]). Split file_read by path class per band: SOURCE-file utilisation 58.9 / 63.1 / 81.9 / 81.2 / **84.4%** — it RISES with context size — while EXTERNAL-file utilisation collapses 51.4 / 70.7 / 34.3 / 23.8 / **7.7%**, and external reads are 52-92% of file_read tokens in every band. Pooled: file_read is 35.0% over all paths but **77.0%** over repo source, which is 18.4% of its token volume. So the decline was never decay in how well source files are used. CONSEQUENCE: the granularity intervention is NOT supported — codescout's source reads are already excellent and improving with pressure — and [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]]'s headline falls with it. Second instance of composition masquerading as a size effect after [[provenance-subsystem-recovered-entries:PV-47]]'s left arm, and the third time overall that a pooled average concealed a changing mix.
**Evidence:** round13.json
**Gated on:** -
