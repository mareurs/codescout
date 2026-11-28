---
kind: entry
status: settled
title: 'PV-58: THE DOMAIN TEST: can the things compared even have the same mix, given what they are?'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-58
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** THE DOMAIN TEST — can the things compared even have the same mix, given what they are?
**Detail:** The design-time prior form of the composition check, and it costs nothing. The empirical version ('confirm the mix is constant across conditions') needs data. The cheaper version asks whether the compared things CAN share a mix given what they are. [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]] fails it at the definition of the tools: **symbol_lookup can only return repo source; file_read can return anything.** That was a specialist judged against a generalist over the generalist's whole caseload, 81.6% of which is content the specialist cannot touch — detectable with no measurement at all. The reversal is sharper than 'no difference': like-for-like on repo source, file_read is 77.0% against symbol_lookup 72.3% and search 71.6%. The raw tool is marginally AHEAD, which is sensible in hindsight — reading a whole source file usually means you needed it, whereas a symbol listing is often scanned and discarded. SCOPE: the empirical mix check ([[provenance-subsystem-recovered-entries:PV-57]]'s method) remains necessary for comparisons that PASS the domain test, e.g. file_read across context bands where the domain is constant and only the mix moved.
**Evidence:** [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]]; [[provenance-subsystem-recovered-entries:PV-57]]; round13.json
**Gated on:** -

#### PV-58 — THE DOMAIN TEST: can the things compared even have the same mix, given what they are?
`hazard` · **settled**
